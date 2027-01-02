// SPDX-License-Identifier: GPL-3.0-only

//! What does not fit yet, and why. It only gets shorter: a case that is not here fails, and one that fits has to go.

/// Parts by their files, and scripts and commands by their names in the tables.
pub struct Known {
    pub why: &'static str,
    pub cases: &'static [&'static str],
}

pub const CASES: &[Known] = &[
    Known {
        why: "Every work of NFC brings the whole driver, the rings and the longest wait of the antenna, also one that uses none of it.",
        cases: &[
            "nfc-act",
            "nfc-act-number",
            "nfc-act-other",
            "nfc-change",
            "nfc-change-other",
            "nfc-draft-other",
            "nfc-felica",
            "nfc-felica-facts",
            "nfc-felica-more",
            "nfc-open",
            "nfc-read-blocks",
            "nfc-save",
            "nfc-save-other",
            "nfc-scan",
            "nfc-tag-facts",
            "nfc-ticket",
            "nfc-ticket-facts",
            "nfc-ticket-more",
            "nfc-unlock",
            "nfc-unlock-felica",
            "nfc-unlock-slix",
        ],
    },
    Known {
        why: "The future of Sub-GHz and the memory of its parts are as large as the largest of all its works, and the speaker is beside them.",
        cases: &[
            "subghz-agent-keep",
            "subghz-details",
            "subghz-found",
            "subghz-inside",
            "subghz-listen",
            "subghz-name",
            "subghz-radio",
            "subghz-record-name",
            "subghz-saved",
        ],
    },
    Known { why: "The window of an archive is beside the largest part of the files.", cases: &["files-unpack"] },
    Known {
        why: "The screen of the scripts stays beside the script, and both halves of the engine need their place.",
        cases: &["a script in JavaScript", "a script in TypeScript"],
    },
];

/// How many apps do not open. Each that does makes it smaller.
pub const APPS: usize = 7;
/// Why they do not.
pub const WHY_APPS: &str = "They are larger than what is left beside the one who runs them.";
