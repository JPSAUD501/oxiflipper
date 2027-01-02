// SPDX-License-Identifier: GPL-3.0-only

//! What a trial says to an app in its cage, and hears of it.

use core::future::poll_fn;

use oxiflipper_calls::{Did, Event, Rest};
use oxiflipper_kit::{Device, Sound};
use oxiflipper_sandbox::{Comes, End, Guest, Now, Slots, Window};

use crate::{cage::Cage, errand::Worker};

pub type App<'a, S, D> = Guest<'a, 'a, Cage<'a>, Worker, S, D>;

/// Tells the app something, and gives what `hear` made of what it did.
pub async fn tell<S: Sound, D: Device + Slots, T>(
    guest: &mut App<'_, S, D>,
    event: Event<'_>,
    now: Now,
    hear: impl Fn(Did<'_>) -> T,
) -> Result<T, End> {
    let length = guest.begin(&event, false, &now)?;
    let length = guest.cross(length).await?;
    let mut heard = None;
    guest.said(length, &mut |did| heard = Some(hear(did)))?;
    heard.ok_or(End::Nonsense)
}

/// Ready when something is there for the app, or for its driver.
#[allow(dead_code, reason = "not every trial has a driver")]
pub async fn comes(window: &Window) {
    poll_fn(|cx| window.poll_comes(cx)).await;
}

/// The app hears of that. None is that its screen stays.
#[allow(dead_code, reason = "not every trial has a driver")]
pub async fn come<S: Sound, D: Device + Slots, T>(
    guest: &mut App<'_, S, D>,
    now: Now,
    hear: impl Fn(Did<'_>) -> T,
) -> Result<Option<T>, End> {
    let (event, is_led) = match guest.window().take() {
        None => return Ok(None),
        Some(Comes::News { is_key }) => (Event::News(Rest::FOLLOWS), is_key),
        Some(Comes::Pulses { part, most }) => (Event::Pulses { part, most }, false),
        Some(Comes::Strokes { from, most }) => (Event::Strokes { from, most }, false),
    };
    let length = guest.begin(&event, is_led, &now)?;
    let length = guest.cross(length).await?;
    if !matches!(event, Event::News(_)) {
        return guest.gives(length).await.map(|()| None);
    }
    let mut heard = None;
    guest.said(length, &mut |did| heard = Some(hear(did)))?;
    Ok(heard)
}
