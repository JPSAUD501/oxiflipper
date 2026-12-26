// SPDX-License-Identifier: GPL-3.0-only

//! The two areas of the device that a theme has to do with, in the shell that all of them run in.

oxiflipper_ui::areas! {
    first home: Home = oxiflipper_area_home::Home;
    look: Look = oxiflipper_area_look::Look;
}
