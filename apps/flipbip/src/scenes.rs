// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
/// More than a wallet takes in the pictures.
const WORK: Step = Step::Wait(5_000);

const EMPTY: Card = Card::In(&[]);
const SAVED: Card = Card::In(&[(".flipbip.key", KEY), (".flipbip.dat", DATA)]);

pub const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: EMPTY, steps: &[] },
    Scene { name: "with a saved wallet", card: SAVED, steps: &[] },
    Scene { name: "the rest of its rows", card: SAVED, steps: &[UP] },
    Scene { name: "working", card: SAVED, steps: &[OK, Step::Wait(500)] },
    Scene { name: "the addresses of Bitcoin", card: SAVED, steps: &[OK, WORK] },
    Scene { name: "what else there is", card: SAVED, steps: &[OK, WORK, UP] },
    Scene { name: "an address of Bitcoin", card: SAVED, steps: &[OK, WORK, OK] },
    Scene { name: "an address of Ethereum", card: SAVED, steps: &[DOWN, OK, WORK, DOWN, OK] },
    Scene { name: "an address of Dogecoin", card: SAVED, steps: &[DOWN, DOWN, OK, WORK, OK, LEFT] },
    Scene { name: "an address of Zcash", card: SAVED, steps: &[DOWN, DOWN, DOWN, OK, WORK, OK] },
    Scene { name: "its codes are saved", card: SAVED, steps: &[OK, WORK, UP, UP, OK] },
    Scene { name: "the keys", card: SAVED, steps: &[OK, WORK, UP, OK] },
    Scene { name: "the seed", card: SAVED, steps: &[OK, WORK, UP, OK, OK] },
    Scene { name: "a public key", card: SAVED, steps: &[OK, WORK, UP, OK, DOWN, DOWN, DOWN, OK] },
    Scene { name: "the words", card: SAVED, steps: &[UP, UP, UP, UP, UP, UP, UP, OK] },
    Scene { name: "how safe it is", card: SAVED, steps: &[UP, OK] },
    Scene { name: "deleting", card: SAVED, steps: &[UP, UP, OK] },
    Scene { name: "a passphrase that was typed", card: SAVED, steps: PASSPHRASE },
    Scene { name: "a longer one, with each space told", card: SAVED, steps: LONG_PASSPHRASE },
    Scene { name: "working with it", card: SAVED, steps: WITH_PASSPHRASE },
    Scene {
        name: "what to do with it",
        card: SAVED,
        steps: &[UP, UP, UP, UP, UP, UP, OK, Step::Type("correct horse"), BACK],
    },
    Scene {
        name: "codes that are saved with it",
        card: SAVED,
        steps: &[UP, UP, UP, UP, UP, UP, OK, Step::Type("correct horse"), OK, UP, UP, UP, UP, UP, OK, WORK, UP, UP, OK],
    },
    Scene {
        name: "a letter that is not for a passphrase",
        card: SAVED,
        steps: &[UP, UP, UP, UP, UP, UP, OK, Step::Type("Пароль")],
    },
    Scene { name: "how many words", card: EMPTY, steps: &[OK] },
    Scene { name: "words that the chip chose", card: EMPTY, steps: &[OK, DOWN, OK] },
    Scene { name: "why a die", card: EMPTY, steps: &[DOWN, OK, DOWN, OK] },
    Scene { name: "rolling it", card: EMPTY, steps: &[DOWN, OK, DOWN, OK, OK, UP, OK, UP, UP, OK, OK, DOWN, OK] },
    Scene { name: "losing the rolls", card: EMPTY, steps: &[DOWN, OK, DOWN, OK, OK, UP, OK, UP, OK, BACK] },
    Scene { name: "always the same face", card: EMPTY, steps: SAME },
    Scene { name: "new words", card: EMPTY, steps: ROLLED },
    Scene { name: "after the last of them", card: EMPTY, steps: ROLLED_TO_END },
    Scene { name: "a new wallet is saved", card: EMPTY, steps: ROLLED_AND_SAVED },
    Scene { name: "a wallet that is not saved", card: EMPTY, steps: ROLLED_AND_USED },
    Scene { name: "the addresses of one that is not saved", card: EMPTY, steps: ROLLED_AND_SEEN },
    Scene { name: "leaving it", card: EMPTY, steps: ROLLED_AND_LEFT },
    Scene { name: "the first letter of a word", card: EMPTY, steps: &[DOWN, DOWN, OK, OK] },
    Scene { name: "the second letter", card: EMPTY, steps: &[DOWN, DOWN, OK, OK, RIGHT, OK] },
    Scene { name: "words to choose from", card: EMPTY, steps: &[DOWN, DOWN, OK, OK, OK, DOWN, OK] },
    Scene { name: "going back to the words so far", card: EMPTY, steps: SOME_WORDS },
    Scene { name: "losing them", card: EMPTY, steps: LOSING_WORDS },
    Scene { name: "words that do not match", card: EMPTY, steps: WRONG_WORDS },
    Scene { name: "looking for the wrong one", card: EMPTY, steps: WRONG_WORD },
    Scene { name: "replacing the saved wallet", card: SAVED, steps: REPLACING },
    Scene { name: "no card", card: Card::Out, steps: &[] },
    Scene { name: "why it does not open without one", card: Card::Out, steps: &[OK] },
    Scene { name: "damaged files", card: DAMAGED, steps: &[OK] },
    Scene { name: "a card that is pulled out", card: SAVED, steps: &[OK, WORK, UP, UP, Step::PullCard, OK] },
];

const DAMAGED: Card = Card::In(&[(".flipbip.key", KEY), (".flipbip.dat", "fb01\n")]);
const PASSPHRASE: &[Step] = &[UP, UP, UP, UP, UP, UP, OK, Step::Type("correct horse")];
const LONG_PASSPHRASE: &[Step] = &[UP, UP, UP, UP, UP, UP, OK, Step::Type("nobody guesses it - blue_whale/2 red")];
const WITH_PASSPHRASE: &[Step] = &[
    UP,
    UP,
    UP,
    UP,
    UP,
    UP,
    OK,
    Step::Type("correct horse"),
    BACK,
    BACK,
    DOWN,
    DOWN,
    DOWN,
    DOWN,
    DOWN,
    DOWN,
    OK,
    Step::Wait(1_000),
];

/// The first ways of a list, one after the other in one.
const fn all<const MOST: usize>(parts: &[&[Step]]) -> [Step; MOST] {
    let (mut steps, mut count, mut part) = ([Step::Wait(0); MOST], 0, 0);
    while part < parts.len() {
        let mut at = 0;
        while at < parts[part].len() {
            steps[count] = parts[part][at];
            (count, at) = (count + 1, at + 1);
        }
        part += 1;
    }
    steps
}

const TO_DIE: &[Step] = &[DOWN, OK, DOWN, OK, OK];
/// Ten rolls, with each face.
const TEN: &[Step] = &[OK, OK, UP, OK, UP, OK, OK, UP, OK, UP, OK, OK, UP, OK, OK, UP];
const LAST_TEN: &[Step] = TEN.split_at(TEN.len() - 1).0;
const FIVE_OF_ONE: &[Step] = &[OK; 5];
const SAME: &[Step] = &all::<55>(&[
    TO_DIE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
    FIVE_OF_ONE,
]);
const ROLLED: &[Step] = &all::<84>(&[TO_DIE, TEN, TEN, TEN, TEN, LAST_TEN]);
const ROLLED_TO_END: &[Step] = &all::<86>(&[ROLLED, &[UP, UP]]);
const ROLLED_AND_SAVED: &[Step] = &all::<87>(&[ROLLED_TO_END, &[OK]]);
const ROLLED_AND_USED: &[Step] = &all::<86>(&[ROLLED, &[UP, OK]]);
const ROLLED_AND_SEEN: &[Step] = &all::<89>(&[ROLLED_AND_USED, &[OK, WORK, UP]]);
const ROLLED_AND_LEFT: &[Step] = &all::<87>(&[ROLLED_AND_USED, &[BACK]]);

const TO_LETTERS: &[Step] = &[DOWN, DOWN, OK, DOWN, OK];
/// "abandon", which is the first of the first of the first.
const ABANDON: &[Step] = &[OK, OK, OK];
const THREE: &[Step] = &all::<9>(&[ABANDON, ABANDON, ABANDON]);
const SOME_WORDS: &[Step] = &all::<15>(&[TO_LETTERS, THREE, &[BACK]]);
const LOSING_WORDS: &[Step] = &all::<16>(&[SOME_WORDS, &[BACK]]);
const WRONG_WORDS: &[Step] = &all::<41>(&[TO_LETTERS, THREE, THREE, THREE, THREE]);
const WRONG_WORD: &[Step] = &all::<43>(&[WRONG_WORDS, &[OK, UP]]);
const REPLACING: &[Step] = &all::<92>(&[&[UP, UP, UP, UP, UP], ROLLED, &[UP, UP, OK]]);

/// As Momentum's app writes them, for the phrase that BIP39 has as its first example.
const KEY: &str = "fb0139fff84ce7d362a4f3846163f20313e44d185d5b04e1ff92375dbcee9bd50fa0e60ecc656c7afc6db9f6541633b89996\
     a149bf723710251cbef78ba4332765a9e7a217f13e38863b10d42ba5ce92dbbbde6c0ad54c32d3a6d670103d0ee6444ccd32\
     13752f6f554eb617ee9b15b00e85d39d668c98c3cfdeba0fd2666a9916ce\n";
const DATA: &str = "fb01b9ab34ccabf15079f01a869c3147726e214553ae9dff214e79a4ae800001cfd0ec72a657be01c3b86331c64d5e5ef8e3\
     69dc4a33e37566e0b489bd54b42d4b84cb284fb886e314d16fd52087aaf4d488399b12f6fe53ab0a0ad002457c567ca0e258\
     89c6aa948611a599919bfdc405c43ddb5395edfa55a5c00cb69e9b47b723c4d213aecac8c421835d4cab9c9ee24dc1155ed8\
     84765d862780a48daf00594b4b47113099d81c91cfa04d8b116f81f09ebe53e71417ac082dabeaffadef7c775b329c42c205\
     0513f58552685d1a50b8e27df0a92fd75262073b40dd2baafe5797789fa5c0122c26750ccec36192982a573b8cd683782690\
     004551eb14f5f01e\n";
