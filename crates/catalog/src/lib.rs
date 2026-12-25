// SPDX-License-Identifier: GPL-3.0-only

//! The areas of the device, one line for each. This is the only place that knows all of them, so whoever writes one
//! changes one line here and nothing else outside of their own folder. How is in docs/architecture/areas.md.

#![no_std]
#![forbid(unsafe_code)]

mod system;

pub use system::{OPEN, System};

system::areas! {
    // A line that says `begun` shows only where the feature of that name is on, which is never on the device. The menu
    // has them in this order.
    first home: Home = oxiflipper_area_home::Home;
    infrared: Infrared = oxiflipper_area_infrared::Infrared, begun;
    subghz: Subghz = oxiflipper_area_subghz::Subghz;
    nfc: Nfc = oxiflipper_area_nfc::Nfc;
    rfid: Rfid = oxiflipper_area_rfid::Rfid;
    ibutton: Ibutton = oxiflipper_area_ibutton::Ibutton;
    files: Files = oxiflipper_area_files::Files, begun;
    badusb: Badusb = oxiflipper_area_badusb::Badusb;
    remote: Remote = oxiflipper_area_remote::Remote;
    u2f: U2f = oxiflipper_area_u2f::U2f;
    gpio: Gpio = oxiflipper_area_gpio::Gpio;
    scripts: Scripts = oxiflipper_area_scripts::Scripts;
    apps: Apps = oxiflipper_area_apps::Apps;
    findmy: Findmy = oxiflipper_area_findmy::Findmy;
    look: Look = oxiflipper_area_look::Look;
    connection: Connection = oxiflipper_area_connection::Connection;
    agents: Agents = oxiflipper_area_agents::Agents;
    update: Update = oxiflipper_area_update::Update;
    settings: Settings = oxiflipper_area_settings::Settings;
    debug: Debug = oxiflipper_area_debug::Debug;
}
