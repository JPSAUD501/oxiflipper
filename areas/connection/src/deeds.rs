// SPDX-License-Identifier: GPL-3.0-only

//! What a program did, in the words of the person: "Sent", with a picture of its kind.

use oxiflipper_design::Icon;
use oxiflipper_ui::{Both, Language};

/// What has no words of ours is there by its name.
pub fn verb(operation: &str, language: Language) -> &str {
    words(operation).map_or(operation, |words| words.of(language))
}

/// So that who goes through them sees what was sent, written, deleted or read without a word. All else was run.
pub fn icon(operation: &str) -> Icon {
    let (area, act) = operation.split_once('.').unwrap_or(("", operation));
    match (area, act) {
        ("signal" | "radio", "send") => Icon::Radio,
        (_, "delete" | "empty" | "format" | "wipe" | "reset" | "remove" | "forget") => Icon::Trash,
        (_, "read" | "measure") => Icon::Eye,
        (_, "move") => Icon::Move,
        (_, "save" | "edit" | "record" | "write" | "mkdir" | "copy" | "create" | "add" | "set") => Icon::Pencil,
        _ => Icon::Play,
    }
}

/// The name of the file, for one that is on the card.
pub fn name_of(thing: &str) -> &str {
    match thing.rsplit_once('/') {
        Some((_, name)) if !name.is_empty() => name,
        _ => thing,
    }
}

/// All that does more than read or listen is here, by the names that the link writes down.
fn words(operation: &str) -> Option<Both> {
    Some(match operation {
        "signal.send" => Both("Sent", "Enviou"),
        "subghz.save" | "tag.save" => Both("Saved", "Salvou"),
        "subghz.record" => Both("Recorded", "Gravou"),
        "subghz.edit" | "tag.edit" => Both("Changed", "Mudou"),
        "subghz.frequencies" => Both("Changed the frequencies", "Mudou as frequências"),
        "tag.read" => Both("Read a tag", "Leu uma tag"),
        "tag.use" => Both("Was a tag for a reader", "Foi uma tag para um leitor"),
        "tag.copy" => Both("Copied to a tag", "Copiou para uma tag"),

        "storage.write" => Both("Wrote", "Escreveu"),
        "storage.mkdir" => Both("Made the folder", "Criou a pasta"),
        "storage.move" | "file.move" => Both("Moved", "Moveu"),
        "storage.delete" | "file.delete" => Both("Deleted", "Apagou"),
        "storage.extract" | "file.unpack" => Both("Unpacked", "Extraiu"),
        "file.copy" => Both("Copied", "Copiou"),
        "trash.restore" => Both("Brought back from the trash", "Tirou algo da lixeira"),
        "trash.empty" => Both("Emptied the trash", "Esvaziou a lixeira"),
        "card.format" => Both("Erased the SD card", "Apagou o cartão SD"),
        "card.release" => Both("Let go of the SD card", "Soltou o cartão SD"),
        "card.use" => Both("Used the SD card again", "Voltou a usar o cartão SD"),
        "card.measure" => Both("Measured the SD card", "Mediu o cartão SD"),
        "backup.create" | "settings.save" => Both("Made a backup", "Fez um backup"),
        "backup.restore" | "settings.restore" => Both("Restored a backup", "Restaurou um backup"),

        "app.start" | "app.load" | "home.open" => Both("Opened", "Abriu"),
        "app.exit" => Both("Closed the app", "Fechou o app"),
        "app.press" | "app.tap" | "app.data" | "app.signal" => Both("Used the app", "Usou o app"),
        "app.install" => Both("Installed an app", "Instalou um app"),
        "app.delete" => Both("Deleted an app", "Apagou um app"),

        "badusb.type" | "computer.type" => Both("Typed on a computer", "Digitou em um computador"),
        "computer.press" | "meeting.press" => Both("Pressed keys on a computer", "Apertou teclas em um computador"),
        "computer.point" | "computer.click" => Both("Used the mouse of a computer", "Usou o mouse de um computador"),
        "computer.connect" => Both("Connected to a computer", "Conectou a um computador"),
        "computer.keep_awake" => Both("Kept a computer awake", "Manteve um computador acordado"),

        "pins.set" | "pin.set_mode" | "pin.set_pull" | "pin.write" => Both("Used the pins", "Usou os pinos"),
        "pins.power" | "pin.set_power" => Both("Switched the 5 V", "Ligou ou desligou os 5 V"),
        "serial.open" => Both("Opened the serial port", "Abriu a porta serial"),
        "chips.write" => Both("Wrote to a chip", "Escreveu em um chip"),

        "find.start" => Both("Turned the beacon on", "Ligou o localizador"),
        "find.stop" => Both("Turned the beacon off", "Desligou o localizador"),
        "find.save" => Both("Changed the beacon", "Trocou o localizador"),

        "settings.set" => Both("Changed the setting", "Mudou o ajuste"),
        "clock.set" => Both("Set the clock", "Acertou o relógio"),
        "alarm.save" => Both("Set an alarm", "Marcou um alarme"),
        "alarm.delete" => Both("Deleted an alarm", "Apagou um alarme"),
        "alarm.answer" => Both("Answered an alarm", "Respondeu a um alarme"),
        "look.use" => Both("Used the theme", "Usou o tema"),
        "favorites.add" => Both("Added the favorite", "Adicionou o favorito"),
        "favorites.move" => Both("Moved a favorite", "Moveu um favorito"),
        "favorites.remove" => Both("Removed a favorite", "Tirou um favorito"),
        "menu.add" => Both("Put in the menu", "Colocou no menu"),
        "menu.move" | "menu.remove" | "menu.reset" => Both("Changed the menu", "Mudou o menu"),
        "arrows.set" | "arrows.reset" => Both("Changed the arrows", "Mudou as setas"),
        "dolphin.set" | "dolphin.go_up" => Both("Changed the dolphin", "Mudou o golfinho"),
        "crash.delete" => Both("Deleted a crash", "Apagou uma falha"),

        "screen.choose" => Both("Chose", "Escolheu"),
        "screen.press" | "key.press" => Both("Pressed", "Apertou"),
        "key.type" => Both("Typed here", "Digitou aqui"),
        "display.start" => Both("Drew on the display", "Desenhou na tela"),
        "lock.now" => Both("Locked the device", "Bloqueou o aparelho"),
        "lock.open" => Both("Unlocked the device", "Desbloqueou o aparelho"),
        "device.alert" => Both("Made the device ring", "Fez o aparelho tocar"),
        "device.reboot" => Both("Restarted the device", "Reiniciou o aparelho"),
        "device.off" => Both("Turned the device off", "Desligou o aparelho"),
        "device.reset" => Both("Reset the device", "Redefiniu o aparelho"),
        "device.wipe" => Both("Erased the device", "Apagou o aparelho"),
        "device.recovery" => Both("Went to the recovery", "Entrou na recuperação"),
        "device.update" | "update.install" => Both("Installed", "Instalou"),
        "update.repair" => Both("Repaired the files", "Reparou os arquivos"),

        "light.set" | "vibration.set" | "sound.play" | "display.test" | "radio.send" | "infrared.test"
        | "field.set" | "usb.set" | "card.follow" => Both("Tested the device", "Testou o aparelho"),

        "connection.forget" => Both("Forgot", "Esqueceu"),
        "connection.leave" => Both("Left", "Saiu"),
        "job.stop" => Both("Stopped a job", "Parou um trabalho"),
        _ => return None,
    })
}
