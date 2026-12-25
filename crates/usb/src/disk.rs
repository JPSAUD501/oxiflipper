// SPDX-License-Identifier: GPL-3.0-only

use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Timer};
use embassy_usb::{
    class::msc::device::{AsyncBlockDevice, Config, MscClass, State, StopReason},
    driver::{Driver, EndpointType},
};
use oxiflipper_hid::Name;

use crate::{
    Device, Line, MANUFACTURER, Room, VENDOR,
    device::{config, options, plain},
};

const PRODUCT: u16 = 0x5720;
/// How much current it may take, in milliamperes. The other roles ask for 500.
const POWER: u16 = 100;
/// What the disk calls itself where the computer lists its drives.
const MAKER: &str = "Flipper";
const NAME: &str = "Mass Storage";
const VERSION: &str = "0001";
/// Nothing says when the computer has read that the eject worked, and a drive that goes away before that is an error to
/// it.
const FAREWELL: Duration = Duration::from_millis(500);

/// A drive whose blocks are behind a [door](AsyncBlockDevice), which whoever has the image file answers.
pub struct Disk<'d, D: Driver<'d>> {
    class: MscClass<'d, D>,
    line: &'d Line,
}

pub struct DiskState<'d> {
    name: Name<16>,
    /// The name of the image, which tells the computer one disk from another. USB has no room for a longer one.
    number: Name<126>,
    class: State<'d>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    /// The person ejected it at the computer, which has written all of it by then.
    Ejected,
    /// It went away without that: the cable is out, or the computer went to sleep or off.
    Gone,
}

impl Default for DiskState<'_> {
    fn default() -> Self {
        Self { name: Name::EMPTY, number: Name::EMPTY, class: State::new() }
    }
}

impl<'d, D: Driver<'d>> Disk<'d, D> {
    /// The name is the Flipper's, and the image's is the one of its file, without the ending.
    pub fn start(
        driver: D,
        room: &'d mut Room<'d, DiskState<'d>>,
        name: Option<&str>,
        image: &str,
    ) -> (Device<'d, D>, Self) {
        let line = &room.line;
        let state = &mut room.state;
        state.name = Name::new(name.unwrap_or("Flipper"));
        state.number = Name::new(image);

        let mut config = config(VENDOR, PRODUCT);
        plain(&mut config);
        config.max_power = POWER;
        config.manufacturer = Some(MANUFACTURER);
        config.product = Some(state.name.as_str());
        config.serial_number = Some(state.number.as_str());
        let mut builder = room.pages.builder(driver, config);

        let mut config = Config::new().vendor_id(MAKER).product_id(NAME).product_revision_level(VERSION);
        config.out_endpoint_options = options(EndpointType::Bulk);
        config.in_endpoint_options = options(EndpointType::Bulk);
        let class = MscClass::new(&mut builder, &mut state.class, config);
        (Device::new(builder, line, &mut room.requests, None), Self { class, line })
    }

    pub const fn line(&self) -> &'d Line {
        self.line
    }

    /// Lets the computer read and write once it is there. The buffer holds what is on its way, and has to be at least one
    /// block: the longer it is, the fewer times the card is asked.
    pub async fn serve<B: AsyncBlockDevice>(&mut self, door: &mut B, buffer: &mut [u8]) -> Ended {
        self.line.here().await;
        match select(self.line.gone(), self.class.run(door, buffer)).await {
            Either::Second(StopReason::Ejected) => {
                select(self.line.gone(), Timer::after(FAREWELL)).await;
                Ended::Ejected
            }
            Either::First(()) | Either::Second(_) => Ended::Gone,
        }
    }
}
