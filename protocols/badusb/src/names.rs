// SPDX-License-Identifier: GPL-3.0-only

//! The words of the language that name something to press.

use oxiflipper_hid::{Buttons, Key, Media, Modifiers};

const KEYS: &[(&str, Key)] = &[
    ("DOWNARROW", Key::DOWN),
    ("DOWN", Key::DOWN),
    ("LEFTARROW", Key::LEFT),
    ("LEFT", Key::LEFT),
    ("RIGHTARROW", Key::RIGHT),
    ("RIGHT", Key::RIGHT),
    ("UPARROW", Key::UP),
    ("UP", Key::UP),
    ("ENTER", Key::ENTER),
    ("BREAK", Key::PAUSE),
    ("PAUSE", Key::PAUSE),
    ("CAPSLOCK", Key::CAPS_LOCK),
    ("DELETE", Key::DELETE),
    ("BACKSPACE", Key::BACKSPACE),
    ("END", Key::END),
    ("ESC", Key::ESCAPE),
    ("ESCAPE", Key::ESCAPE),
    ("HOME", Key::HOME),
    ("INSERT", Key::INSERT),
    ("NUMLOCK", Key::NUM_LOCK),
    ("PAGEUP", Key::PAGE_UP),
    ("PAGEDOWN", Key::PAGE_DOWN),
    ("PRINTSCREEN", Key::PRINT_SCREEN),
    ("SCROLLLOCK", Key::SCROLL_LOCK),
    ("SPACE", Key::SPACE),
    ("TAB", Key::TAB),
    ("MENU", Key::MENU),
    ("APP", Key::MENU),
];

const MEDIA: &[(&str, Media)] = &[
    ("POWER", Media::POWER),
    ("REBOOT", Media::RESET),
    ("SLEEP", Media::SLEEP),
    ("LOGOFF", Media::LOG_OFF),
    ("EXIT", Media::EXIT),
    ("HOME", Media::HOME),
    ("BACK", Media::BACK),
    ("FORWARD", Media::FORWARD),
    ("REFRESH", Media::REFRESH),
    ("SNAPSHOT", Media::SNAPSHOT),
    ("PLAY", Media::PLAY),
    ("PAUSE", Media::PAUSE),
    ("PLAY_PAUSE", Media::PLAY_PAUSE),
    ("NEXT_TRACK", Media::NEXT_TRACK),
    ("PREV_TRACK", Media::PREVIOUS_TRACK),
    ("STOP", Media::STOP),
    ("EJECT", Media::EJECT),
    ("MUTE", Media::MUTE),
    ("VOLUME_UP", Media::VOLUME_UP),
    ("VOLUME_DOWN", Media::VOLUME_DOWN),
    ("FN", Media::GLOBE),
    ("BRIGHT_UP", Media::BRIGHTNESS_UP),
    ("BRIGHT_DOWN", Media::BRIGHTNESS_DOWN),
];

pub(crate) const MODIFIERS: &[(&str, Modifiers)] = &[
    ("CTRL", Modifiers::LEFT_CTRL),
    ("CONTROL", Modifiers::LEFT_CTRL),
    ("SHIFT", Modifiers::LEFT_SHIFT),
    ("ALT", Modifiers::LEFT_ALT),
    ("GUI", Modifiers::LEFT_GUI),
    ("WINDOWS", Modifiers::LEFT_GUI),
];

fn find<T: Copy>(names: &[(&str, T)], word: &str) -> Option<T> {
    names.iter().find(|(name, _)| *name == word).map(|(_, value)| *value)
}

/// Such as "ENTER" or "F5". A letter has no name: see [`Layout`](crate::Layout).
pub fn key(word: &str) -> Option<Key> {
    let function = || word.strip_prefix('F').filter(|number| !number.starts_with(['0', '+']))?.parse().ok();
    find(KEYS, word).or_else(|| Key::function(function()?))
}

/// Such as "VOLUME_UP". Some are the name of a key too.
pub fn media(word: &str) -> Option<Media> {
    find(MEDIA, word)
}

/// Such as "CTRL".
pub fn modifier(word: &str) -> Option<Modifiers> {
    find(MODIFIERS, word)
}

pub(crate) fn button(word: &str) -> Option<Buttons> {
    match word {
        "LEFTCLICK" | "LEFT_CLICK" => Some(Buttons::LEFT),
        "RIGHTCLICK" | "RIGHT_CLICK" => Some(Buttons::RIGHT),
        "MIDDLECLICK" | "MIDDLE_CLICK" | "WHEELCLICK" | "WHEEL_CLICK" => Some(Buttons::MIDDLE),
        _ => None,
    }
}
