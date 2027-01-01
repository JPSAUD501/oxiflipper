// SPDX-License-Identifier: GPL-3.0-only

//! The areas of the device, one line for each. This is the only place that knows all of them, so whoever writes one
//! changes one line here and nothing else outside of their own folder. How is in docs/architecture/areas.md.

#![no_std]
#![forbid(unsafe_code)]

oxiflipper_ui::areas! {
    // A line that says `begun` shows only where the feature of that name is on, which is never on the device. The menu
    // has them in this order.
    first home: Home = oxiflipper_area_home::Home;
    mine: Mine = oxiflipper_area_home::Mine;
    infrared: Infrared = oxiflipper_area_infrared::Infrared, begun;
    subghz: Subghz = oxiflipper_area_subghz::Subghz, begun;
    nfc: Nfc = oxiflipper_area_nfc::Nfc, begun;
    rfid: Rfid = oxiflipper_area_rfid::Rfid, begun;
    ibutton: Ibutton = oxiflipper_area_ibutton::Ibutton, begun;
    files: Files = oxiflipper_area_files::Files, begun;
    badusb: Badusb = oxiflipper_area_badusb::Badusb, begun;
    computer: Computer = oxiflipper_area_computer::Computer, begun;
    login: Login = oxiflipper_area_login::Login, begun;
    pins: Pins = oxiflipper_area_pins::Pins, begun;
    scripts: Scripts = oxiflipper_area_scripts::Scripts, begun;
    mods: Mods = oxiflipper_area_mods::Mods, begun;
    find: Find = oxiflipper_area_find::Find, begun;
    look: Look = oxiflipper_area_look::Look, begun;
    connection: Connection = oxiflipper_area_connection::Connection, begun;
    agents: Agents = oxiflipper_area_agents::Agents;
    update: Update = oxiflipper_area_update::Update, begun;
    parts: Parts = oxiflipper_area_parts::Parts, begun;
    settings: Settings = oxiflipper_area_settings::Settings;
    diagnostics: Diagnostics = oxiflipper_area_diagnostics::Diagnostics, begun;
}

pub use oxiflipper_area_pins::TvColors;
use oxiflipper_ports::Uart;

/// The colors that go out with each picture of the display, for the TV of a Video Game Module.
pub fn tv_colors<M: oxiflipper_ui::Memory>(system: &System<M>, look: &oxiflipper_ui::settings::Look) -> TvColors {
    oxiflipper_area_pins::ForTv::tv_colors(&system.options.pins, look)
}

/// For the works that tell what they find while they go on.
#[cfg(feature = "begun")]
mod told {
    use super::Found;

    macro_rules! told {
        ($($area:ident: $its:ty,)+) => {
            $(
                impl From<$its> for Found {
                    fn from(found: $its) -> Self {
                        Self::$area(found)
                    }
                }
            )+
        };
    }

    told! {
        Home: oxiflipper_area_home::Found,
        Mine: oxiflipper_area_home::mine::Found,
        Infrared: oxiflipper_area_infrared::Found,
        Subghz: oxiflipper_area_subghz::Found,
        Nfc: oxiflipper_area_nfc::Found,
        Rfid: oxiflipper_area_rfid::Found,
        Ibutton: oxiflipper_area_ibutton::Found,
        Files: oxiflipper_area_files::Found,
        Badusb: oxiflipper_area_badusb::Found,
        Computer: oxiflipper_area_computer::Found,
        Login: oxiflipper_area_login::Found,
        Pins: oxiflipper_area_pins::Found,
        Scripts: oxiflipper_area_scripts::Found,
        Mods: oxiflipper_area_mods::Found,
        Find: oxiflipper_area_find::Found,
        Look: oxiflipper_area_look::Found,
        Connection: oxiflipper_area_connection::Found,
        Update: oxiflipper_area_update::Found,
        Parts: oxiflipper_area_parts::Found,
        Settings: oxiflipper_area_settings::Found,
        Diagnostics: oxiflipper_area_diagnostics::Found,
    }
}

/// Where the device waits for a module to call. It does not when the person turned that off.
pub fn waits_for_modules_on<M: oxiflipper_ui::Memory>(system: &System<M>) -> Option<Uart> {
    oxiflipper_area_pins::ForModules::waits_on(&system.options.pins)
}
