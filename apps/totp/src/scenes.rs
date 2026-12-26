// SPDX-License-Identifier: GPL-3.0-only

//! The ways to each screen. The accounts are made up: their secret is the one of the examples in RFC 6238, locked with
//! the key that the stage has in the chip.

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const BACK: Step = Step::Press(Key::Back);

macro_rules! file {
    ($scheme:literal, $slot:literal, $settings:literal, $lock:literal, $($account:expr),* $(,)?) => {
        Card::In(&[("totp.conf", concat!(
            "Filetype: Flipper TOTP plugin config file\nVersion: 14\nCryptoVersion: ", $scheme, "\nCryptoKeySlot: ",
            $slot, "\n", $settings, "Salt: 5D 3A 91 C4 E7 72 0B 18 F6 4F 88 93 A1 D2 06 7E\n", $lock, $($account),*
        ))])
    };
}

/// With no PIN.
macro_rules! open {
    ($settings:literal, $($account:expr),* $(,)?) => {
        file!("3", "12", $settings, "Crypto: 1B B7 49 AD 15 FF BD B7 87 C6 22 8D EC C0 5D E7\nPinIsSet: false\n",
            $($account),*)
    };
}

macro_rules! account {
    ($name:literal, $rest:literal) => {
        concat!(
            "TokenName: ",
            $name,
            "\nTokenSecret: FE 41 6A 30 3E 37 FF 71 F2 21 C9 5A 1B 87 AD 0D C6 0A FB A0 5E 02 A2 A9 4F C8 05 CE 63 73 \
             DC C8\nTokenSecretLength: 20\n",
            $rest
        )
    };
}

const MANY: Card = open!(
    "AutomationMethod: 3\n",
    account!("Mail", "TokenDigits: 6\n"),
    account!("Bank", "TokenDigits: 8\nTokenType: 1\nTokenCounter: 29 00 00 00 00 00 00 00\n"),
    account!("Games", "TokenAlgo: 3\nTokenDigits: 5\n"),
    account!(
        "Server room in Porto Alegre",
        "TokenAlgo: 1\nTokenDigits: 8\nTokenDuration: 60\nTokenAutomationFeatures: 5\n"
    ),
    account!("", "TokenDigits: 5\n"),
    "TokenName: Old phone\nTokenSecret: 9\n",
);
const ONE: Card = open!("", account!("Mail", "TokenDigits: 6\n"));
const IN_PARTS: Card = open!("UITokenDigitGrouping: 2\nFont: 2\n", account!("Mail", "TokenDigits: 8\n"));
/// Up, Right, Down and Left.
const WITH_PIN: Card = file!(
    "3",
    "12",
    "",
    "Crypto: 01 BF A8 3E 64 4F A5 22 10 D9 1F CA DD 95 51 2A\nPinIsSet: true\n",
    "TokenName: Mail\nTokenSecret: D4 FB 55 37 9F 6B 81 2D 61 A5 B2 DF 0B 24 23 2C 5D DA C1 23 7C E5 81 23 74 03 36 \
     73 0C 27 A4 E6\nTokenSecretLength: 20\n",
);
/// Locked as secrets were before the way of today.
const OLD: Card = file!(
    "2",
    "12",
    "",
    "Crypto: 61 78 21 ED D0 75 8E F2 B7 70 27 E7 EF B9 63 D2\nPinIsSet: false\n",
    "TokenName: Mail\nTokenSecret: 47 65 80 3D 7D 71 29 87 FB 71 CE 88 99 0B 29 1B DA C1 EC 23 FF ED EA C0 B4 CE 49 7E \
     0D A7 1E 51\nTokenSecretLength: 20\n",
);
/// Locked as they were at first.
const OLDEST: Card = file!(
    "1",
    "2",
    "",
    "Crypto: 76 47 70 9B AB 73 33 B2 5D 9C EB 12 20 E9 3C F5\nPinIsSet: false\n",
    "TokenName: Mail\nTokenSecret: C8 B1 CF FE 0A 82 E5 40 CB C9 3E 8F D4 71 55 00 28 44 7E B3 CF B0 8A 5A 9E B3 8B \
     B3 65 58 A9 14\nTokenSecretLength: 20\n",
);
/// Its lock is not one that this device could have made.
const OF_ANOTHER: Card = file!(
    "3",
    "12",
    "",
    "Crypto: 01 BF A8 3E 64 4F A5 22 10 D9 1F CA DD 95 51 2A\nPinIsSet: false\n",
    account!("Mail", ""),
);
/// Locked with the key of the firmware, before everything on the device was deleted.
const ERASED: Card = file!(
    "3",
    "0",
    "",
    "Crypto: 1B B7 49 AD 15 FF BD B7 87 C6 22 8D EC C0 5D E7\nPinIsSet: true\nOwnKey: 01 02 03 04 05 06 07 08\n",
    account!("Mail", ""),
);
const BROKEN: Card = Card::In(&[("totp.conf", "Filetype: Flipper TOTP plugin config file\nVersion: 99\n")]);
const EMPTY: Card = Card::In(&[]);

pub const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: MANY, steps: &[] },
    Scene { name: "a code for each use", card: MANY, steps: &[RIGHT] },
    Scene { name: "a code of letters", card: MANY, steps: &[RIGHT, RIGHT] },
    Scene { name: "a long name and eight digits", card: MANY, steps: &[LEFT, LEFT, LEFT] },
    Scene { name: "no name", card: MANY, steps: &[LEFT, LEFT] },
    Scene { name: "a secret that is none", card: MANY, steps: &[LEFT] },
    Scene { name: "what to do with an account", card: MANY, steps: &[OK] },
    Scene { name: "what to do with one that counts", card: MANY, steps: &[RIGHT, OK, DOWN, DOWN] },
    Scene { name: "another place for it", card: MANY, steps: &[OK, DOWN, DOWN, DOWN, RIGHT, RIGHT] },
    Scene { name: "what to do with one of a long name", card: MANY, steps: &[LEFT, LEFT, LEFT, OK, UP] },
    Scene { name: "looking for a cable", card: MANY, steps: &[OK, OK] },
    Scene { name: "typing by cable", card: MANY, steps: &[OK, OK, Step::Wait(500)] },
    Scene { name: "looking for a computer by Bluetooth", card: MANY, steps: &[OK, DOWN, OK] },
    Scene { name: "before the QR code", card: MANY, steps: &[OK, UP, UP, OK] },
    Scene { name: "the QR code", card: MANY, steps: &[OK, UP, UP, OK, OK] },
    Scene {
        name: "the QR code of a long name",
        card: MANY,
        steps: &[LEFT, LEFT, LEFT, OK, UP, UP, OK, Step::Wait(9_000), OK],
    },
    Scene { name: "to delete one", card: MANY, steps: &[OK, UP, OK] },
    Scene { name: "one is deleted", card: MANY, steps: &[OK, UP, OK, DOWN, OK] },
    Scene { name: "more", card: WITH_PIN, steps: &[UP, RIGHT, DOWN, LEFT, OK, DOWN] },
    Scene { name: "a new account", card: ONE, steps: &[DOWN, OK] },
    Scene {
        name: "a new account with its secret",
        card: ONE,
        steps: &[DOWN, OK, OK, Step::Type("Mail"), DOWN, OK, Step::Type("GEZDGNBVGY3TQOJQ")],
    },
    Scene {
        name: "one that counts, in the editor",
        card: MANY,
        steps: &[RIGHT, OK, DOWN, DOWN, DOWN, OK, UP, UP, UP, UP, UP],
    },
    Scene {
        name: "one that ends with Enter, in the editor",
        card: MANY,
        steps: &[LEFT, LEFT, LEFT, OK, DOWN, DOWN, OK, UP],
    },
    Scene {
        name: "what is no secret",
        card: ONE,
        steps: &[DOWN, OK, OK, Step::Type("Mail"), DOWN, OK, Step::Type("999"), UP, UP, OK],
    },
    Scene { name: "changes that were not saved", card: ONE, steps: &[DOWN, OK, OK, Step::Type("Mail"), BACK] },
    Scene { name: "the settings", card: MANY, steps: &[DOWN, DOWN, OK] },
    Scene { name: "another time zone", card: MANY, steps: &[DOWN, DOWN, OK, LEFT, LEFT, LEFT, DOWN, LEFT, LEFT] },
    Scene { name: "how it types", card: MANY, steps: &[DOWN, DOWN, OK, UP, UP, UP, UP, UP] },
    Scene { name: "the last settings", card: MANY, steps: &[DOWN, DOWN, OK, UP] },
    Scene { name: "how the digits look", card: MANY, steps: &[DOWN, DOWN, OK, DOWN, DOWN, OK] },
    Scene {
        name: "digits in three parts",
        card: MANY,
        steps: &[DOWN, DOWN, OK, DOWN, DOWN, DOWN, RIGHT, RIGHT, UP, OK, RIGHT],
    },
    Scene { name: "eight digits in two parts", card: IN_PARTS, steps: &[] },
    Scene { name: "the first time", card: EMPTY, steps: &[] },
    Scene { name: "no accounts yet", card: EMPTY, steps: &[OK] },
    Scene { name: "the PIN", card: WITH_PIN, steps: &[] },
    Scene { name: "a part of the PIN", card: WITH_PIN, steps: &[UP, RIGHT, DOWN] },
    Scene { name: "a wrong PIN", card: WITH_PIN, steps: &[UP, OK] },
    Scene { name: "a new PIN", card: EMPTY, steps: &[DOWN, OK] },
    Scene {
        name: "a long one, again",
        card: EMPTY,
        steps: &[DOWN, OK, UP, OK, UP, UP, UP, UP, UP, UP, UP, UP, UP, UP, UP, UP, UP, UP, UP, UP],
    },
    Scene { name: "not the same again", card: EMPTY, steps: &[DOWN, OK, UP, OK, DOWN, OK] },
    Scene { name: "the PIN is another", card: ONE, steps: &[DOWN, DOWN, OK, UP, OK, UP, OK, UP, OK] },
    Scene {
        name: "to have no PIN any more",
        card: WITH_PIN,
        steps: &[UP, RIGHT, DOWN, LEFT, OK, DOWN, DOWN, OK, UP, OK],
    },
    Scene { name: "a file from before is a new one", card: OLD, steps: &[] },
    Scene { name: "a file with the first lock", card: OLDEST, steps: &[] },
    Scene { name: "a file from before all was deleted", card: ERASED, steps: &[] },
    Scene { name: "a file of another device", card: OF_ANOTHER, steps: &[] },
    Scene { name: "a file that is broken", card: BROKEN, steps: &[] },
    Scene { name: "no card", card: Card::Out, steps: &[] },
    Scene { name: "the card is pulled out", card: MANY, steps: &[Step::PullCard, RIGHT] },
];
