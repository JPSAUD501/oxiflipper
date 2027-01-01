// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_modules::{Build, Listed, Manifest, header};
use oxiflipper_pretend::{Device, run};
use oxiflipper_storage::Storage;
use oxiflipper_update::has_files;

const PARTS: [Listed; 2] = [part("nfc.mod", 40), part("subghz.mod", 16)];
const OURS: Manifest = Manifest { build: Build([7; 16]), lent: &[], modules: &PARTS };

const fn part(name: &'static str, image: u32) -> Listed {
    Listed { name, hash: [0; 32], image, cold: 0, zeros: 8, moves: 4 }
}

#[test]
fn the_files_are_there_with_each_part_of_this_build() {
    let card = Device::new().card;
    let has_them = || {
        let mut storage = Storage::new(card.clone());
        run(async {
            storage.mount().await.expect("a card");
            has_files(&mut storage, &OURS).await
        })
    };
    let put = |name: &str, build: Build, image: usize| {
        let bytes = [&header(build, [1, 2, 3])[..], &vec![0; image + 4]].concat();
        card.put(&format!("oxiflipper/parts/{name}"), &bytes);
    };
    assert_eq!(has_them(), Ok(false));
    put("nfc.mod", OURS.build, 40);
    put("subghz.mod", OURS.build, 16);
    assert_eq!(has_them(), Ok(false), "nobody knows which files came with it");
    card.put("Manifest", b"V:0\n");
    assert_eq!(has_them(), Ok(true));
    put("subghz.mod", Build([8; 16]), 16);
    assert_eq!(has_them(), Ok(false), "it is of another version");
    put("subghz.mod", OURS.build, 15);
    assert_eq!(has_them(), Ok(false), "it was not copied to its end");
}
