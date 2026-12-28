// SPDX-License-Identifier: GPL-3.0-only

//! Made-up mods, for the pictures of the documentation and the checks that go over all screens.

use oxiflipper_design::{Line, Scroll, Text};
use oxiflipper_ports::mods::{
    About, Bus, Delete, Dots, Installed, Key, Listed, ModName, Refusal, Right, Rights, Trust, Wiring,
};
use oxiflipper_ui::{Both, words::card};

use crate::{
    Among, How, Mods, Screen, Under, What,
    known::Known,
    words::{NOT_DONE, NOT_HERE, ONE_IS_OPEN, TOO_MANY_FAVORITES},
};

/// A snake, a clock and a ladder, as their makers would draw them.
const ICONS: [Dots; 3] = [
    [0, 0, 0xFC, 0, 0x04, 0, 0x7C, 0, 0x40, 0, 0x7F, 0, 0x01, 0, 0xFF, 0, 0, 0],
    [0x38, 0, 0x44, 0, 0x92, 0, 0x11, 1, 0x71, 1, 0x01, 1, 0x82, 0, 0x44, 0, 0x38, 0],
    [0x82, 0, 0xFE, 0, 0x82, 0, 0x82, 0, 0xFE, 0, 0x82, 0, 0x82, 0, 0xFE, 0, 0x82, 0],
];

fn listed(name: &str, at: usize) -> Listed {
    let key = Key::Mod(Text::of(name));
    Listed { key, name: Text::of(name), icon: ICONS.get(at).copied(), bytes: 42 << 10, refused: None }
}

fn with(mut mods: Mods, all: impl IntoIterator<Item = Listed>) -> Mods {
    let mut count = 0;
    for listed in all {
        mods.window.put(count, listed);
        count += 1;
    }
    mods.window.ends(count);
    mods
}

fn games() -> Mods {
    let names = ["Doom", "Minesweeper", "Snake", "Solitaire", "Tetris"];
    with(Mods::list(Among::games()), names.into_iter().enumerate().map(|(at, name)| listed(name, at)))
}

fn snake() -> About {
    let mut rights = Rights::default();
    rights.set(Right::Keyboard, true);
    rights.set(Right::Write, true);
    rights.set(Right::Radio, false);
    rights.set(Right::Identity, false);
    About {
        key: Key::Mod(Text::of("snake")),
        name: Text::of("Snake"),
        purpose: Text::of("Eat the apples and mind your tail"),
        version: Text::of("1.2"),
        maker: Text::of("Oxiflipper"),
        trust: Trust::Checked,
        bytes: 42 << 10,
        file_bytes: Some(1_300_000),
        folder: Text::of("snake"),
        before: None,
        rights,
        wiring: Wiring::default(),
        transmits: false,
        made_for: Text::of("0.4"),
        here: Text::of("0.3"),
        license: Text::of("GPL-3.0"),
        path: Text::of("/ext/apps/Games/Snake.oxi"),
        refused: None,
    }
}

/// One that sends.
fn remote() -> About {
    About {
        key: Key::Mod(Text::of("fan-remote")),
        name: Text::of("Fan Remote"),
        purpose: Text::of("Turns a ceiling fan on and off"),
        transmits: true,
        path: Text::of("/ext/apps/Sub-GHz/Fan Remote.oxi"),
        ..snake()
    }
}

/// One that is new on the card.
fn plain() -> About {
    About {
        name: Text::of("GPS Speedometer"),
        purpose: Text::of("How fast you go, from a GPS module"),
        trust: Trust::Unknown,
        file_bytes: None,
        folder: Text::default(),
        rights: Rights::default(),
        wiring: Wiring { bus: Some(Bus::Serial), pins: [13, 14, 0, 0, 0, 0] },
        path: Text::of("/ext/apps/GPIO/GPS Speedometer.oxi"),
        ..snake()
    }
}

fn at(about: About, screen: Screen) -> Mods {
    let (name, key) = (about.name.clone(), Some(about.key.clone()));
    Mods { name, key, known: Some(Known::new(about)), ..Mods::new(screen) }
}

pub(crate) fn give_all(give: &mut dyn FnMut(&'static str, Mods)) {
    let groups = |folders: &[&str], count| {
        let mut mods = Mods { has_groups: true, ..Mods::new(Screen::Groups) };
        folders.iter().for_each(|folder| mods.groups.push(folder));
        mods.groups.mods = Some(count);
        mods
    };
    let all = [
        "Games",
        "NFC",
        "RFID",
        "iButton",
        "Sub-GHz",
        "Infrared",
        "GPIO",
        "Bluetooth",
        "USB",
        "Media",
        "Tools",
        "Da Ana",
    ];
    let under = Under::Nothing;
    give("", groups(&all, 120));
    give("end", Mods { group: 12, ..groups(&all, 120) });
    give("too-many", Mods { group: 13, ..groups(&["Mine"; 13], 13) });
    give("empty", groups(&[], 0));
    give("opening", Mods { has_groups: true, ..Mods::new(Screen::Groups) });

    give("", games());
    give("end", Mods { row: 5, ..games() });
    give("pick", Mods { is_picking: true, ..games() });
    let codes = ["Barcode", "QR Code"].into_iter().zip([9, 1]).map(|(name, at)| listed(name, at));
    give("", with(Mods::list(Among::For(Line::of("/ext/notas/Wi-Fi.txt"))), codes));
    let odd = |refused, name| Listed { refused, ..listed(name, 9) };
    give(
        "other-firmware",
        with(
            Mods::list(Among::All),
            [
                odd(Some(Refusal::OtherFirmware), "flappy_bird"),
                Listed { key: Key::Script(Text::of("Scripts/hello.js")), ..odd(None, "hello") },
                odd(None, "Weather Station"),
            ],
        ),
    );
    let word = || Mods::list(Among::With(Text::of("Snaek")));
    give("nothing", with(word(), []));
    give("opening", Mods::list(Among::games()));
    give("", Mods::new(Mods::find()));

    let unknown = |selected| Screen::Unknown { under, selected };
    give("", at(plain(), unknown(0)));
    give("transmits", at(About { trust: Trust::Unknown, ..remote() }, unknown(1)));
    let newer = |name, selected| {
        at(About { trust: Trust::Unknown, before: Some(Text::of(name)), ..snake() }, Screen::Newer { under, selected })
    };
    give("", newer("Snake", 0));
    give("long", newer("GPS Speedometer", 1));
    give("", at(remote(), Screen::Transmits { under }));
    let opening = Screen::Opening { under, what: What::Key(snake().key), how: How::Asking };
    give("", at(snake(), opening));
    for (words, refusal) in [
        ("", Refusal::Gone),
        ("damaged", Refusal::Damaged),
        ("too-old", Refusal::TooOld),
        ("too-new", Refusal::TooNew),
        ("never", Refusal::OtherDevice),
        ("broke", Refusal::Broke),
    ] {
        give(words, at(snake(), Screen::Problem { under, refusal }));
    }
    give("", at(snake(), Screen::Reason { under, refusal: Refusal::TooNew, scroll: Scroll::default() }));
    let nobody = Mods::new(Screen::Reason { under, refusal: Refusal::Gone, scroll: Scroll::default() });
    give("gone", nobody);
    let nothing = Both("", "");
    for (words, heading, why) in [
        ("", NOT_DONE, nothing),
        ("busy", NOT_DONE, ONE_IS_OPEN),
        ("favorites", NOT_DONE, TOO_MANY_FAVORITES),
        ("planned", NOT_DONE, NOT_HERE),
    ] {
        give(words, at(snake(), Screen::NotDone { under, heading: heading.into(), why: why.into() }));
    }
    give("card", Mods::new(Screen::NotDone { under, heading: card::NOT_READ.into(), why: nothing.into() }));

    give("", Mods { screen: Screen::Manage, row: 2, ..games() });
    give("", at(snake(), Screen::Item { selected: 0 }));
    give("end", at(snake(), Screen::Item { selected: 5 }));
    give("new", at(plain(), Screen::Item { selected: 0 }));
    let loading = Mods { known: None, ..at(snake(), Screen::Item { selected: 0 }) };
    give("opening", loading);
    let details = |down| Screen::Details { is_alone: false, scroll: Scroll::down(down) };
    give("", at(snake(), details(0)));
    give("end", at(snake(), details(40)));
    give("unknown", at(plain(), details(0)));
    give("transmits", at(remote(), details(7)));
    give("", at(snake(), Screen::Rights { selected: 0, change: None }));
    give("", at(snake(), Screen::Delete { selected: 0, fits_trash: true }));
    give("too-large", at(snake(), Screen::Delete { selected: 0, fits_trash: false }));

    let id = || Text::of("snake");
    give(
        "",
        Mods::new(Screen::Installing {
            path: Line::of("/ext/Download/Snake.oxi"),
            folder: Text::of("Games"),
            is_unsigned: false,
            percent: Some(40),
        }),
    );
    let installed = Installed { id: id(), version: Text::of("1.2"), replaced: None };
    give("", Mods::new(Screen::Installed(installed)));
    let how = Delete { is_for_good: false, keeps_files: false };
    give("", Mods::new(Screen::Deleting { under, key: Key::Mod(id()), how, percent: Some(40) }));
    give("", Mods { name: ModName::default(), ..Mods::new(Screen::Deleted { under, number: Some(7) }) });
    give("for-good", Mods::new(Screen::Deleted { under, number: None }));
}
