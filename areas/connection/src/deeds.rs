// SPDX-License-Identifier: GPL-3.0-only

//! What a program did, in the words of the person: "Sent Gate".

use oxiflipper_design::Line;
use oxiflipper_ui::Language;

use crate::{Did, words::*};

pub fn sentence(did: &Did, language: Language) -> Line {
    let (operation, thing) = (did.operation.as_str(), name_of(did.thing.as_str()));
    // What has no words of ours is there by its name.
    let what = words(operation).map_or(operation, |words| words.of(language));
    let space = if thing.is_empty() { "" } else { " " };
    Line::from_format(format_args!("{what}{space}{thing}"))
}

/// The name of the file, for one that is on the card.
pub fn name_of(thing: &str) -> &str {
    match thing.rsplit_once('/') {
        Some((_, name)) if !name.is_empty() => name,
        _ => thing,
    }
}

/// What was done, by the names that the link writes down.
macro_rules! deeds {
    ($($names:literal => $words:ident,)+) => {
        /// A line for each, with the names of what is said the same way.
        const NAMES: &str = concat!($($names, "\n"),+);
        static WORDS: [Word; [$($names),+].len()] = [$($words),+];
    };
}

// Those with a thing go on with its name, and the others are whole. All that does more than read or listen is here.
deeds! {
    "signal.send" => SENT,
    "subghz.save tag.save" => SAVED,
    "subghz.record" => RECORDED,
    "subghz.edit tag.edit" => CHANGED,
    "subghz.frequencies" => CHANGED_THE_FREQUENCIES,
    "tag.read" => READ_A_TAG,
    "tag.use" => WAS_A_TAG_FOR_A_READER,
    "tag.copy" => COPIED_TO_A_TAG,
    "storage.write" => WROTE,
    "storage.mkdir" => MADE_THE_FOLDER,
    "storage.move file.move" => MOVED,
    "storage.delete file.delete" => DELETED,
    "storage.extract file.unpack" => UNPACKED,
    "file.copy" => COPIED,
    "trash.restore" => BROUGHT_BACK,
    "trash.empty" => EMPTIED_THE_TRASH,
    "card.format" => ERASED_THE_SD_CARD,
    "card.release" => LET_GO_OF_THE_SD_CARD,
    "card.use" => USED_THE_CARD,
    "card.measure" => MEASURED_THE_SD_CARD,
    "backup.create settings.save" => MADE_A_BACKUP,
    "backup.restore settings.restore" => RESTORED_A_BACKUP,
    "app.start app.load home.open" => OPENED,
    "app.exit" => CLOSED_THE_APP,
    "app.press app.tap app.data app.signal" => USED_THE_APP,
    "app.install" => INSTALLED_AN_APP,
    "app.delete" => DELETED_AN_APP,
    "badusb.type computer.type" => TYPED_ON_A_COMPUTER,
    "computer.press meeting.press" => PRESSED_KEYS,
    "computer.point computer.click" => USED_THE_MOUSE,
    "computer.connect" => CONNECTED_TO_A_COMPUTER,
    "computer.keep_awake" => KEPT_A_COMPUTER_AWAKE,
    "pins.set pin.set_mode pin.set_pull pin.write" => USED_THE_PINS,
    "pins.power pin.set_power" => SWITCHED_THE_5_V,
    "serial.open" => OPENED_THE_SERIAL_PORT,
    "chips.write" => WROTE_TO_A_CHIP,
    "find.start" => TURNED_THE_BEACON_ON,
    "find.stop" => TURNED_THE_BEACON_OFF,
    "find.save" => CHANGED_THE_BEACON,
    "settings.set" => CHANGED_THE_SETTING,
    "clock.set" => SET_THE_CLOCK,
    "alarm.save" => SET_AN_ALARM,
    "alarm.delete" => DELETED_AN_ALARM,
    "alarm.answer" => ANSWERED_AN_ALARM,
    "look.use" => USED_THE_THEME,
    "favorites.add" => ADDED_THE_FAVORITE,
    "favorites.move" => MOVED_A_FAVORITE,
    "favorites.remove" => REMOVED_A_FAVORITE,
    "menu.add" => PUT_IN_THE_MENU,
    "menu.move menu.remove menu.reset" => CHANGED_THE_MENU,
    "arrows.set arrows.reset" => CHANGED_THE_ARROWS,
    "dolphin.set dolphin.go_up" => CHANGED_THE_DOLPHIN,
    "crash.delete" => DELETED_A_CRASH,
    "screen.choose" => CHOSE,
    "screen.press key.press" => PRESSED,
    "key.type" => TYPED_HERE,
    "display.start" => DREW_ON_THE_DISPLAY,
    "lock.now" => LOCKED_THE_DEVICE,
    "lock.open" => UNLOCKED_THE_DEVICE,
    "device.alert" => MADE_THE_DEVICE_RING,
    "device.reboot" => RESTARTED_THE_DEVICE,
    "device.off" => TURNED_THE_DEVICE_OFF,
    "device.reset" => RESET_THE_DEVICE,
    "device.wipe" => ERASED_THE_DEVICE,
    "device.recovery" => WENT_TO_THE_RECOVERY,
    "device.update update.install" => INSTALLED,
    "update.repair" => REPAIRED_THE_FILES,
    "light.set vibration.set sound.play display.test radio.send infrared.test field.set usb.set card.follow" => TESTED_THE_DEVICE,
    "connection.forget" => FORGOT,
    "connection.leave" => LEFT,
    "job.stop" => STOPPED_A_JOB,
}

fn words(operation: &str) -> Option<Word> {
    let at = NAMES.lines().position(|names| names.split(' ').any(|name| name == operation))?;
    WORDS.get(at).copied()
}
