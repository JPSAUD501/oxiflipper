// SPDX-License-Identifier: GPL-3.0-only

//! What does not fit yet, and why. It only gets shorter: a case that is not here fails, and one that fits has to go.

/// Parts by their files, and scripts and commands by their names in the tables.
pub struct Known {
    pub why: &'static str,
    pub cases: &'static [&'static str],
}

/// What does not fit even when nothing was there before.
pub const ALONE: &[Known] = &[
    Known {
        why: "Every work of NFC brings the whole driver, the rings and the longest wait of the antenna, also one that uses none of it.",
        cases: &[
            "nfc",
            "nfc-act",
            "nfc-act-number",
            "nfc-act-other",
            "nfc-change",
            "nfc-change-other",
            "nfc-copy",
            "nfc-desfire-facts",
            "nfc-desfire-more",
            "nfc-draft",
            "nfc-draft-other",
            "nfc-felica",
            "nfc-felica-facts",
            "nfc-felica-more",
            "nfc-memory",
            "nfc-open",
            "nfc-read-blocks",
            "nfc-save",
            "nfc-save-other",
            "nfc-scan",
            "nfc-tag",
            "nfc-tag-facts",
            "nfc-tag-more",
            "nfc-talk",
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
            "subghz-kept",
            "subghz-learn",
            "subghz-listen",
            "subghz-name",
            "subghz-radio",
            "subghz-record-name",
            "subghz-saved",
            "subghz-saved-details",
            "subghz-teach",
        ],
    },
    Known {
        why: "The part that learns and the one that edits are large, with a work beside them.",
        cases: &["infrared-edit", "infrared-learn"],
    },
    Known {
        why: "The window of an archive is beside the largest part of the files.",
        cases: &["files-jobs", "files-unpack"],
    },
    Known {
        why: "The 34 KB to read a package are beside the whole code of the screens.",
        cases: &["update", "update-install"],
    },
    Known {
        why: "The screen of the scripts stays beside the script, and both halves of the engine need their place.",
        cases: &["a script in JavaScript", "a script in TypeScript"],
    },
];

/// What fits alone and not after something else.
pub const AFTER: &[Known] = &[
    Known {
        why: "A work or what it keeps asks the arena itself, so the code of what was open before stays in its way.",
        cases: &[
            "connection",
            "files-answer",
            "ibutton-copy",
            "login",
            "mine-once",
            "mods",
            "nfc-begin",
            "parts",
            "pins",
            "pins-serial",
            "pins-wired",
            "rfid-record",
            "scripts",
            "subghz",
            "subghz-agent-record",
            "subghz-agent-send",
            "subghz-agent-teach",
            "subghz-choose",
            "subghz-counter",
            "subghz-draft",
            "subghz-save",
            "subghz-trouble",
            "update-backup",
        ],
    },
    Known {
        why: "The block of a program that connected while something else was open stays in the middle, or code that went leaves a hole.",
        cases: &[
            "an install by command",
            "computer",
            "diagnostics-reach",
            "files",
            "files-make",
            "ibutton",
            "infrared",
            "infrared-agent",
            "infrared-save",
            "infrared-universal",
            "mine",
            "nfc-desfire",
            "nfc-read-other",
            "nfc-tag-memory",
            "rfid",
            "rfid-copy",
            "rfid-keep",
            "rfid-type",
            "settings",
            "subghz-agent-decode",
            "subghz-agent-file",
            "subghz-agent-listen",
            "subghz-agent-look",
            "subghz-agent-new",
            "subghz-agent-save",
            "subghz-new",
            "subghz-record",
            "subghz-search",
            "subghz-settings",
            "update-repair",
        ],
    },
];

/// How many apps do not open. Each that does makes it smaller.
pub const APPS: usize = 22;
/// Why they do not.
pub const WHY_APPS: &str = "Eight are larger than all that is free beside their host. The others open unless a program connected while \
                            something large was open, because its block stays in the middle.";
