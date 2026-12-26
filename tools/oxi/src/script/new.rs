// SPDX-License-Identifier: GPL-3.0-only

//! Begins a script in a folder of its own, with the types that an editor needs beside it. Nothing has to be installed for
//! it, and nothing is built.

use std::{fs, path::Path};

use clap::{Arg, ArgMatches, Command};
use oxiflipper_client::Error;
use serde_json::json;

use crate::{
    ask::here,
    cli::{given, say},
};

const TEMPLATE: &str = include_str!("template.ts");
const SETTINGS: &str = r#"{
  "extends": "./oxiflipper/tsconfig.json",
  "include": ["**/*.ts", "**/*.js"],
  "exclude": ["oxiflipper"]
}
"#;

/// Files of `packages/oxiflipper`, by their names there.
macro_rules! types {
    ($($file:literal)*) => {
        &[$(($file, include_str!(concat!("../../../../packages/oxiflipper/", $file)))),*]
    };
}

const TYPES: &[(&str, &str)] = types! {
    "device.d.ts" "old-scripts.json" "tsconfig.json"
    "library/LICENSE-APACHE" "library/NOTICE" "library/bytes.d.ts" "library/collections.d.ts" "library/iteration.d.ts"
    "library/language.d.ts" "library/outside.d.ts" "library/text.d.ts"
    "modules/badusb.d.ts" "modules/blebeacon.d.ts" "modules/event_loop.d.ts" "modules/flipper.d.ts" "modules/gpio.d.ts"
    "modules/gui.d.ts" "modules/i2c.d.ts" "modules/math.d.ts" "modules/notification.d.ts" "modules/serial.d.ts"
    "modules/spi.d.ts" "modules/storage.d.ts" "modules/subghz.d.ts" "modules/tests.d.ts" "modules/usbdisk.d.ts"
    "modules/vgm.d.ts"
    "modules/gui/button_menu.d.ts" "modules/gui/button_panel.d.ts" "modules/gui/byte_input.d.ts"
    "modules/gui/dialog.d.ts" "modules/gui/empty_screen.d.ts" "modules/gui/file_picker.d.ts" "modules/gui/icon.d.ts"
    "modules/gui/loading.d.ts" "modules/gui/menu.d.ts" "modules/gui/number_input.d.ts" "modules/gui/popup.d.ts"
    "modules/gui/submenu.d.ts" "modules/gui/text_box.d.ts" "modules/gui/text_input.d.ts" "modules/gui/vi_list.d.ts"
    "modules/gui/widget.d.ts"
    "old/badusb.d.ts" "old/blebeacon.d.ts" "old/event_loop.d.ts" "old/i2c.d.ts" "old/serial.d.ts" "old/spi.d.ts"
    "old/storage.d.ts" "old/subghz.d.ts" "old/usbdisk.d.ts" "old/vgm.d.ts"
    "old/gui/file_picker.d.ts" "old/gui/icon.d.ts"
    "shared/bytes.d.ts" "shared/icon-names.d.ts"
    "types/oxiflipper/index.d.ts"
};

pub fn command() -> Command {
    Command::new("new")
        .about("Begins a script in a new folder, which runs as it is and which an editor understands")
        .long_about(
            "Begins a script in a new folder: a small one that runs as it is, and the types with which an editor completes \
             and checks it. The Flipper runs TypeScript itself, so nothing is installed or built.",
        )
        .arg(Arg::new("name").required(true).help("As the Flipper lists it, such as \"Lap timer\". At most 30 letters"))
}

pub fn make(typed: &ArgMatches, is_json: bool) -> Result<(), Error> {
    let name = given(typed, "name");
    let folder = Path::new(name);
    if !is_name(name) {
        let why = "the name of a script has 1 to 30 letters from a to z, digits, spaces, - and _, with a letter or a digit \
                   at both ends";
        return Err(here(folder, why));
    }
    if folder.exists() {
        return Err(here(folder, "it is there already. Say another name"));
    }
    let main = format!("{name}.ts");
    let own = [
        (main.clone(), TEMPLATE.replace("My script", name)),
        ("tsconfig.json".into(), SETTINGS.into()),
        ("README.md".into(), readme(name)),
    ];
    let types = TYPES.iter().map(|(file, content)| (format!("oxiflipper/{file}"), (*content).to_owned()));
    for (file, content) in own.into_iter().chain(types) {
        let path = folder.join(file);
        let made = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, content));
        made.map_err(|why| Error::Here { path, why })?;
    }
    let text = format!(
        "{main} is in the folder {name}. Open that folder in an editor.\nIn it, `oxi script start` runs the script on the \
         Flipper."
    );
    say(&json!({ "folder": folder, "file": folder.join(&main) }), is_json, &text);
    Ok(())
}

/// It is the name of a folder here, of a file on the card, and a text in the script.
fn is_name(name: &str) -> bool {
    let is_edge = |letter: Option<char>| letter.is_some_and(|letter| letter.is_ascii_alphanumeric());
    name.len() <= 30
        && name.chars().all(|letter| letter.is_ascii_alphanumeric() || " -_".contains(letter))
        && is_edge(name.chars().next())
        && is_edge(name.chars().last())
}

fn readme(name: &str) -> String {
    format!(
        "# {name}\n\nA script for a Flipper Zero with Oxiflipper.\n\n```sh\noxi script start            # puts it on the \
         Flipper and runs it\nnpx -p typescript tsc -p .  # finds mistakes from a terminal, as an editor does\n```\n\n\
         `oxiflipper` has the types of what a script can use. They stay here: the Flipper does not need them.\n"
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A module that is missing here would be an error in the editor of whoever uses it.
    #[test]
    fn all_types_of_the_package_come_along() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/oxiflipper");
        let mut folders: Vec<PathBuf> =
            ["library", "modules", "old", "shared", "types"].iter().map(|folder| root.join(folder)).collect();
        let mut there = vec!["device.d.ts".to_owned(), "old-scripts.json".into(), "tsconfig.json".into()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).expect("a folder") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(&root).expect("it is in there").to_string_lossy();
                    there.push(name.replace('\\', "/"));
                }
            }
        }
        there.sort();
        let mut ours: Vec<_> = TYPES.iter().map(|(file, _)| (*file).to_owned()).collect();
        ours.sort();
        assert_eq!(ours, there);
    }
}
