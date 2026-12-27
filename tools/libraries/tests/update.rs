// SPDX-License-Identifier: GPL-3.0-only

//! What an update does with the files of the card that a person may have changed, with the files that the firmware brings
//! and with the updater itself.

use std::path::Path;

use oxiflipper_bundle::Parts;
use oxiflipper_libraries::Files;

#[path = "../../../crates/update/tests/common/mod.rs"]
mod common;

use common::{Flipper, ours, package};

const PAGE: usize = 4096;

#[test]
fn an_update_keeps_what_the_person_made_and_what_they_changed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let new = oxiflipper_libraries::card(&root).expect("all of it is there");
    let (old_firmware, new_firmware) = (ours(2, PAGE), ours(3, PAGE));
    let with = |image: &[u8], files: &Files| Parts { resources: Some(files.clone()), ..package(Some(image), &[]) };
    let like = |end: &str| new.keys().find(|path| path.ends_with(end)).expect("it is in the package").clone();
    let (countries, makers) = (like("iso3166.lfrfid"), like("vendors.nfc"));

    // The version before had an older list of countries and an older one of the makers, and two files that are no more.
    let mut old = new.clone();
    let (gone, gone_but_changed) = ("infrared/assets/old.ir", "nfc/assets/old.nfc");
    for path in [countries.as_str(), &makers, gone, gone_but_changed] {
        old.insert(path.to_owned(), b"older".to_vec());
    }
    let mut flipper = Flipper::new(&old_firmware);
    flipper.put("old", &with(&old_firmware, &old).files());
    flipper.ask("old");
    flipper.update().expect("the version before");
    assert_eq!(flipper.card.file(&countries).as_deref(), Some(&b"older"[..]));

    // The person adds to a list and to a file that goes, and puts files of their own beside those of the firmware.
    let changed = [makers.as_str(), gone_but_changed];
    for path in changed {
        flipper.card.put(path, b"older, and mine");
    }
    let own = ["subghz/Tesla/Mine.sub", "subghz/assets/setting_user", "nfc/assets/mine.nfc", "lfrfid/assets/mine.txt"];
    for path in own {
        flipper.card.put(path, b"mine");
    }
    flipper.put("new", &with(&new_firmware, &new).files());
    flipper.ask("new");
    flipper.update().expect("an update");

    for (path, bytes) in &new {
        assert_eq!(flipper.card.file(path).as_ref(), Some(bytes), "{path}");
    }
    for path in own {
        assert_eq!(flipper.card.file(path).as_deref(), Some(&b"mine"[..]), "{path}");
    }
    assert_eq!([gone, gone_but_changed].map(|path| flipper.card.file(path)), [None, None]);
    // What they changed is in the trash as they left it, and nothing else is.
    let mut thrown = Vec::new();
    for id in flipper.card.names(".trash").into_iter().filter(|name| !name.ends_with(".txt")) {
        for name in flipper.card.names(&format!(".trash/{id}")) {
            let bytes = flipper.card.file(&format!(".trash/{id}/{name}")).expect("it is there");
            assert_eq!(bytes, b"older, and mine", "{name}");
            thrown.push(name);
        }
    }
    thrown.sort();
    assert_eq!(thrown, ["old.nfc", "vendors.nfc"]);
}
