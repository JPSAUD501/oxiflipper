// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_modules::{Build, Listed, Manifest, Needed, Record, header};
use oxiflipper_pretend::{Device, run};
use oxiflipper_storage::Storage;
use oxiflipper_update::has_files;

const BUILD: Build = Build([7; 16]);
const CUT: Build = Build([9; 16]);
const OURS: Needed = Needed {
    modules: Manifest { build: BUILD, lent: &[], modules: &[part("nfc.mod", 40), part("subghz.mod", 16)] },
    build: CUT,
    pieces: &[Record { listed: part("theme.piece", 24), work: 8 }],
};

const fn part(name: &'static str, image: u32) -> Listed {
    Listed { name, hash: [0; 32], image, cold: 0, zeros: 8, moves: 4 }
}

#[test]
fn the_files_are_there_with_each_part_and_piece_of_this_build() {
    let card = Device::new().card;
    let has_them = || {
        let mut storage = Storage::new(card.clone());
        run(async {
            storage.mount().await.expect("a card");
            has_files(&mut storage, OURS).await
        })
    };
    let put = |name: &str, build: Build, image: usize| {
        let bytes = [&header(build, [1, 2, 3])[..], &vec![0; image + 4]].concat();
        card.put(&format!("oxiflipper/parts/{name}"), &bytes);
    };
    assert_eq!(has_them(), Ok(false));
    put("nfc.mod", BUILD, 40);
    put("subghz.mod", BUILD, 16);
    put("theme.piece", CUT, 24);
    assert_eq!(has_them(), Ok(false), "nobody knows which files came with it");
    card.put("Manifest", b"V:0\n");
    assert_eq!(has_them(), Ok(true));
    put("subghz.mod", Build([8; 16]), 16);
    assert_eq!(has_them(), Ok(false), "it is of another version");
    put("subghz.mod", BUILD, 15);
    assert_eq!(has_them(), Ok(false), "it was not copied to its end");
    put("subghz.mod", BUILD, 16);
    assert_eq!(has_them(), Ok(true));
    put("theme.piece", BUILD, 24);
    assert_eq!(has_them(), Ok(false), "it was cut out of another firmware");
}
