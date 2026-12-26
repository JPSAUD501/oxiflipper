// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);
const BACK: Step = Step::Press(Key::Back);

pub const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: EXAMPLES, steps: &[] },
    Scene { name: "the messages that have signals", card: EXAMPLES, steps: &[OK] },
    Scene { name: "what a message says", card: EXAMPLES, steps: &[OK, OK, Step::Type("A03F38FF"), DOWN] },
    Scene { name: "a value over Max", card: EXAMPLES, steps: &[OK, OK, Step::Type("F0FF38FF"), DOWN] },
    Scene { name: "a message that is too short", card: EXAMPLES, steps: &[OK, OK, Step::Type("A03F"), DOWN, DOWN] },
    Scene { name: "what a log says", card: EXAMPLES, steps: LOG },
    Scene { name: "one signal of the log", card: EXAMPLES, steps: &[DOWN, OK, DOWN, OK, DOWN, DOWN, OK] },
    Scene { name: "what was in the log", card: EXAMPLES, steps: &[DOWN, OK, DOWN, OK, OK] },
    Scene { name: "a file that is no log", card: NOT_A_LOG, steps: LOG },
    Scene { name: "the signals", card: EXAMPLES, steps: &[DOWN, DOWN, OK, DOWN] },
    Scene { name: "the signals by ID", card: EXAMPLES, steps: &[DOWN, DOWN, OK, RIGHT] },
    Scene { name: "long names, and a file that is damaged", card: DAMAGED, steps: &[DOWN, DOWN, OK, DOWN] },
    Scene { name: "why it is damaged", card: DAMAGED, steps: &[DOWN, DOWN, OK, UP, OK] },
    Scene { name: "a signal", card: ONE, steps: EDIT },
    Scene {
        name: "how its bits are read",
        card: ONE,
        steps: &[DOWN, DOWN, OK, DOWN, OK, DOWN, DOWN, DOWN, DOWN, DOWN],
    },
    Scene {
        name: "its end, with changes",
        card: ONE,
        steps: &[DOWN, DOWN, OK, DOWN, OK, DOWN, DOWN, DOWN, DOWN, DOWN, OK, UP, UP, UP, UP, UP, UP, UP],
    },
    Scene { name: "in a .dbc file", card: ONE, steps: &[DOWN, DOWN, OK, DOWN, OK, UP, UP, UP, OK] },
    Scene { name: "to delete it", card: ONE, steps: &[DOWN, DOWN, OK, DOWN, OK, UP, UP, OK] },
    Scene { name: "it is deleted", card: ONE, steps: &[DOWN, DOWN, OK, DOWN, OK, UP, UP, OK, DOWN, OK] },
    Scene { name: "a new signal", card: EXAMPLES, steps: &[UP, OK] },
    Scene { name: "an ID that is none", card: EXAMPLES, steps: &[UP, OK, DOWN, OK, Step::Type("20000000")] },
    Scene {
        name: "bits that no message has",
        card: ONE,
        steps: &[DOWN, DOWN, OK, DOWN, OK, DOWN, DOWN, DOWN, OK, Step::Type("60"), UP, UP, UP, UP, OK],
    },
    Scene {
        name: "changes that were not saved",
        card: ONE,
        steps: &[DOWN, DOWN, OK, DOWN, OK, UP, UP, UP, UP, UP, UP, UP, UP, UP, OK, BACK],
    },
    Scene { name: "no signals yet", card: Card::In(&[]), steps: &[OK] },
    Scene { name: "no card", card: Card::Out, steps: &[OK] },
];

/// The folders come before the files.
const LOG: &[Step] = &[DOWN, OK, DOWN, OK];
const EDIT: &[Step] = &[DOWN, DOWN, OK, DOWN, OK];

const OIL: (&str, &str) = (
    "OilTemp.txt",
    "Filetype: DBC_SIGNAL\nVersion: 1\nSignalName: OilTemp\nCanID: 0x2C1\nStartBit: 4\nBitLength: 12\nEndianness: l\n\
     Signedness: u\nOffset: -50\nScalar: 0.25\nUnit: degC\nMin: -50\nMax: 205\n",
);
const PUMP: (&str, &str) = (
    "Pump_current.txt",
    "Filetype: DBC_SIGNAL\nVersion: 1\nSignalName: Pump current\nCanID: 0x2C1\nStartBit: 16\nBitLength: 16\n\
     Endianness: l\nSignedness: s\nOffset: 0\nScalar: 0.1\nUnit: A\nMin: -100\nMax: 100\n",
);
const ENGINE: (&str, &str) = (
    "EngineRpm.txt",
    "Filetype: DBC_SIGNAL\nVersion: 1\nSignalName: EngineRpm\nCanID: 0x18FEF100\nStartBit: 7\nBitLength: 16\n\
     Endianness: b\nSignedness: u\nOffset: 0\nScalar: 0.25\nUnit: rpm\nMin: 0\nMax: 16000\n",
);

const EXAMPLES: Card = Card::In(&[
    OIL,
    PUMP,
    ENGINE,
    (
        "/ext/drive.log",
        "(1700000000.100000) can0 2C1#A03F38FF\n(1700000000.200000) can0 2C1#803E9600\n\
         (1700000001.250000) can0 2C1#F0FF9600\n(1700000001.300000) can0 2C1#R4\n(1700000002.700000) can0 2C1#903E9600\n",
    ),
]);
const ONE: Card = Card::In(&[OIL]);
const NOT_A_LOG: Card = Card::In(&[OIL, ("/ext/notes.log", "Buy oil\n")]);
const DAMAGED: Card = Card::In(&[
    (
        "Battery.txt",
        "Filetype: DBC_SIGNAL\nVersion: 1\nSignalName: Battery voltage after reset\nCanID: 0x18FEF100\nStartBit: 7\n\
         BitLength: 16\nEndianness: b\nSignedness: u\nOffset: 0\nScalar: 0.001\nUnit: V\nMin: 0\nMax: 16\n",
    ),
    ("Speed.txt", "Filetype: DBC_SIGNAL\nVersion: 1\nSignalName: Speed\nCanID: fast\n"),
]);
