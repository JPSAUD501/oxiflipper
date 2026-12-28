// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_area_look::{self as look, Bench, Found, Tools, Work};
use oxiflipper_ports::{Files, Stop};
use oxiflipper_ui::{Ending, Permit};

use crate::{platform::theme::Wardrobe, ports::backlight::Backlight};

/// Does one work of the area. It takes nothing but the card, so it needs [`NOTHING`](oxiflipper_app::Needs::NOTHING) of the
/// runner. When this is dropped, the light behind the display and the theme are again what the settings say.
///
/// The files are of a desk that the owner of the theme does not use, because a work waits for that one. Whoever has the
/// shell calls [`Wardrobe::choose`] after each use of it, and a work that brought a theme ends when that has its name.
pub async fn work(
    work: &Work,
    permit: Option<&Permit>,
    files: &mut Files<'_>,
    wardrobe: &Wardrobe,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let (mut bench, backlight) = (Bench::new(), Backlight::new());
    let tools = Tools { files, bench: &mut bench, backlight: &backlight, fitting: wardrobe.fitting() };
    match stop.race(|| look::work(work, permit, tools, tell)).await {
        Ok(Ok(())) => Ending::Done,
        Ok(Err(code)) => Ending::Failed(code),
        Err(_) => Ending::Stopped,
    }
}
