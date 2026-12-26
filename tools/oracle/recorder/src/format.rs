// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;
use serde_json::Value;

use crate::Book;

#[derive(Deserialize)]
struct Worked {
    answers: Vec<Value>,
    text: String,
}

const ALL: &str = "Filetype: Flipper test\nVersion: 666\n# This is a comment\nString data: String\nInt32 data: \
                   1234 -6345 7813 0\nUint32 data: 1234 0 5678 4294967295\nFloat data: 1.5 1000.0 -0.25\nBool data: \
                   true false\nHex data: DE AD BE\nHex64 data: 0123456789ABCDEF FEDCBA9876543210\n";

/// What each file is, what is in it, and what is done to it.
const CASES: &[(&str, &str, &[&str])] = &[
    (
        "reads every type",
        ALL,
        &[
            "read_header",
            "read_string \"String data\"",
            "read_int32 \"Int32 data\" 4",
            "read_uint32 \"Uint32 data\" 4",
            "read_float \"Float data\" 3",
            "read_bool \"Bool data\" 2",
            "read_hex \"Hex data\" 3",
            "read_hex_uint64 \"Hex64 data\" 2",
        ],
    ),
    (
        "counts values and looks for keys",
        ALL,
        &[
            "get_value_count \"Int32 data\"",
            "get_value_count \"String data\"",
            "get_value_count Nothing",
            "key_exist \"Hex data\"",
            "key_exist Nothing",
            "key_exist \"Hex\"",
            "read_header",
        ],
    ),
    (
        "a key that was passed is not found again without a rewind",
        ALL,
        &[
            "read_hex \"Hex data\" 3",
            "read_string \"String data\"",
            "read_hex \"Hex data\" 3",
            "rewind",
            "read_string \"String data\"",
        ],
    ),
    (
        "fewer values than there are, and more",
        ALL,
        &[
            "read_uint32 \"Uint32 data\" 2",
            "rewind",
            "read_uint32 \"Uint32 data\" 5",
            "rewind",
            "read_hex \"Hex data\" 1",
            "rewind",
            "read_hex \"Hex data\" 4",
        ],
    ),
    (
        "strict: the next key has to be the one",
        ALL,
        &[
            "strict",
            "read_header",
            "read_string \"String data\"",
            "read_uint32 \"Uint32 data\" 4",
            "read_uint32 \"Uint32 data\" 4",
        ],
    ),
    (
        "writes every type",
        "",
        &[
            "write_header \"Flipper test\" 666",
            "write_comment \"This is a comment\"",
            "write_empty_line",
            "write_string \"String data\" String",
            "write_int32 \"Int32 data\" \"1234 -6345 7813 0 -2147483648\"",
            "write_uint32 \"Uint32 data\" \"1234 0 4294967295\"",
            "write_float \"Float data\" \"1.5 1000 -0.25 0.33 0.1\"",
            "write_bool \"Bool data\" \"true false\"",
            "write_hex \"Hex data\" DEADBE0F",
            "write_hex_uint64 \"Hex64 data\" \"0123456789ABCDEF 5\"",
        ],
    ),
    (
        "floats that are hard to print",
        "",
        &[
            "write_float A \"0.0000004 0.0000005 0.9999999 123456.789 999999999 1000000000 -2000000000 1e-10\"",
            "write_float B \"0.5 1.5 2.5 0.0000015 0.0000025\"",
        ],
    ),
    (
        "floats that are hard to read",
        "A: 1e3 .5 5. +1 -0 0x10 1,5 nan inf\n",
        &["read_float A 7", "rewind", "read_float A 6", "rewind", "read_float A 9"],
    ),
    (
        "numbers that are hard to read",
        "A: +5\nB: 0x10\nC: 010\nD: 4294967296\nE: -1\nF: 5x\nG: 1.5\nH: -2147483649\n",
        &[
            "read_uint32 A 1",
            "read_uint32 B 1",
            "read_uint32 C 1",
            "read_uint32 D 1",
            "read_uint32 E 1",
            "read_uint32 F 1",
            "read_uint32 G 1",
            "read_int32 H 1",
        ],
    ),
    ("booleans that are hard to read", "A: True TRUE 1 yes false tru\n", &["read_bool A 6"]),
    (
        "hex that is hard to read",
        "A: de ad\nB: DEAD\nC: D EA\nD: 0xDE\nE: GG\nF: DE,AD\n",
        &[
            "read_hex A 2",
            "read_hex B 1",
            "rewind",
            "read_hex B 2",
            "read_hex C 1",
            "rewind",
            "read_hex D 1",
            "read_hex E 1",
            "read_hex F 1",
        ],
    ),
    (
        "spaces and tabs around values",
        "Filetype:Flipper test\nVersion:\t1\nA:  1   2 \t3  \nB:   text with  spaces  \n",
        &["read_header", "rewind", "read_string Filetype", "read_uint32 A 3", "read_string B"],
    ),
    (
        "windows line ends",
        "Filetype: Flipper test\r\nVersion: 1\r\nA: 1 2\r\nB: text\r\n",
        &["read_header", "read_uint32 A 2", "read_string B", "update_uint32 A \"3 4 5\"", "write_string C end"],
    ),
    ("no line end after the last value", "A: 1 2\nB: 3 4", &["read_uint32 A 2", "read_uint32 B 2", "write_uint32 C 5"]),
    (
        "a string that is empty",
        "A: \nB:\nC: x\nD:",
        &[
            "read_string A",
            "read_string B",
            "read_string C",
            "read_string D",
            "rewind",
            "get_value_count A",
            "get_value_count D",
        ],
    ),
    (
        "a string with a colon and a number sign",
        "A: http://x # y\n#B: 1\nC#: 2\n D: 3\nE : 4\n",
        &[
            "read_string A",
            "rewind",
            "key_exist B",
            "key_exist C#",
            "key_exist D",
            "key_exist \" D\"",
            "key_exist E",
            "key_exist \"E \"",
        ],
    ),
    (
        "a line without a colon",
        "nonsense\nA: 1\n: 2\n:B: 3\nC: 4\n",
        &["read_uint32 A 1", "read_uint32 B 1", "rewind", "read_uint32 C 1"],
    ),
    (
        "the same key twice",
        "A: 1\nA: 2\nA: 3\n",
        &[
            "read_uint32 A 1",
            "read_uint32 A 1",
            "update_uint32 A 9",
            "read_uint32 A 1",
            "delete_key A",
            "read_uint32 A 1",
        ],
    ),
    (
        "updates keep what is around them",
        ALL,
        &[
            "update_string \"String data\" \"New string\"",
            "update_int32 \"Int32 data\" \"-1 -2\"",
            "update_uint32 \"Uint32 data\" 7",
            "update_float \"Float data\" \"0.5 0.25 0.125 0.0625\"",
            "update_bool \"Bool data\" \"false false true\"",
            "update_hex \"Hex data\" 00",
            "update_uint32 Nothing 1",
            "read_uint32 \"Uint32 data\" 1",
            "rewind",
            "read_hex \"Hex data\" 1",
        ],
    ),
    (
        "inserts what is not there",
        "Filetype: Flipper test\nVersion: 1\nA: 1\nB: 2\n",
        &[
            "insert_or_update_uint32 A \"8 9\"",
            "insert_or_update_uint32 C 3",
            "insert_or_update_string D text",
            "insert_or_update_hex E 0102",
            "insert_or_update_bool F true",
            "insert_or_update_float G 1.5",
            "insert_or_update_int32 H -1",
        ],
    ),
    ("inserts after a last line that has no end", "A: 1\nB: 2", &["insert_or_update_uint32 C 3"]),
    (
        "deletes the first, the middle and the last",
        "A: 1\nB: 2\n# comment\nC: 3\nD: 4\n",
        &["delete_key B", "delete_key D", "delete_key A", "delete_key Nothing", "read_uint32 C 1"],
    ),
    ("deletes a last line that has no end", "A: 1\nB: 2", &["delete_key B", "read_uint32 A 1"]),
    (
        "writes in the middle go over what is there",
        "A: 1\nB: 22222\nC: 3\n",
        &["read_uint32 A 1", "write_uint32 X 7", "read_uint32 C 1"],
    ),
    ("writes at the end", "A: 1\n", &["seek_to_end", "write_uint32 B 2", "rewind", "read_uint32 B 1"]),
    ("headers that are not good", "Filetype: Flipper test\nVersion: x\n", &["read_header"]),
    ("a header without a version", "Filetype: Flipper test\nA: 1\n", &["read_header"]),
    ("a header that is not at the start", "A: 1\nFiletype: Flipper test\nVersion: 1\n", &["read_header"]),
    ("the version before the type", "Version: 1\nFiletype: Flipper test\n", &["read_header"]),
    (
        "a file with bytes that are not text",
        "Filetype: \x01\x7F\nVersion: 1\nA: \u{e9}\x1B\n",
        &["read_header", "read_string A"],
    ),
];

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let mut cases = Vec::new();
    for (name, text, steps) in CASES {
        record_case(oracle, &mut cases, name, text, steps);
    }
    // Upstream reads 32 bytes at a time, and keeps up to 1024 of them when it is buffered. A key or a value that lies
    // over such an edge is where a reader that works in pieces breaks.
    for size in [14, 15, 16, 17, 29, 30, 31, 32, 33, 1009, 1010, 1023, 1024, 1025] {
        let text = format!("#{}\nKey: 11 22 33\nNext: 1234567890\n", "x".repeat(size));
        let steps = ["read_uint32 Key 3", "read_string Next", "update_uint32 Key 4", "read_string Next"];
        record_case(oracle, &mut cases, &format!("a comment of {size} before a key"), &text, &steps);
    }
    book.write("format/steps", cases);
}

fn record_case(oracle: &mut Oracle, cases: &mut Vec<Case>, name: &str, text: &str, steps: &[&str]) {
    let mut ask = |way: &str| -> Option<Worked> {
        oracle.ask(&format!("format {way} {} {}", quote(text.as_bytes()), steps.join(" "))).ok()
    };
    let (Some(worked), Some(buffered)) = (ask("file"), ask("buffered")) else { return };
    if (&worked.answers, &worked.text) != (&buffered.answers, &buffered.text) {
        oracle.note(format!(
            "{name}: a file and a buffered file differ: {:?} {:?} and {:?} {:?}",
            worked.answers, worked.text, buffered.answers, buffered.text
        ));
    }

    let mut case = Case::new(name);
    case.add("file", quote(text.as_bytes()));
    for (step, answer) in steps.iter().zip(&worked.answers) {
        case.add("step", step);
        case.add("answer", said(answer));
    }
    let after: Vec<u8> = worked.text.chars().map(|c| u8::try_from(c).expect("a byte")).collect();
    if after != text.as_bytes() {
        case.add("after", quote(&after));
    }
    cases.push(case);
}

/// `true` and `false` are what a step says of itself. Values are written as a step takes them.
fn said(answer: &Value) -> String {
    match answer {
        Value::String(text) => quote(&text.chars().map(|c| u8::try_from(c).expect("a byte")).collect::<Vec<_>>()),
        Value::Array(values) => values
            .iter()
            .map(|value| match value {
                Value::String(text) if text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit()) => text.clone(),
                value => said(value),
            })
            .collect::<Vec<_>>()
            .join(" "),
        other => other.to_string(),
    }
}
