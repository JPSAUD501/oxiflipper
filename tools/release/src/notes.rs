// SPDX-License-Identifier: GPL-3.0-only

//! The notes of a release: the titles of the pull requests that are in it, for a person who has never seen one. A title
//! already says what changed for whoever uses the Flipper, so only its prefix is put in words.

use std::{collections::BTreeMap, fmt::Write as _, process::Command};

use crate::{
    Result,
    build::{Source, said},
};

const HOME: &str = "https://github.com/JPSAUD501/oxiflipper";
/// The section of `docs/install.md` that goes into the notes as it is, so that nobody has to look for it.
const WARNING: &str = "## What does not work yet";

/// Under which heading the changes to a part of the project come, in this order.
const HEADINGS: [(&str, &[&str]); 11] = [
    ("The device", &["app", "card", "firmware", "header", "home", "power", "settings", "storage", "ui"]),
    ("Sub-GHz", &["cc1101", "subghz"]),
    ("NFC", &["nfc"]),
    ("125 kHz cards and iButton", &["ibutton", "rfid"]),
    ("Infrared", &["infrared"]),
    ("Typing on a computer, and security keys", &["badusb", "login", "u2f", "usb"]),
    ("Bluetooth", &["beacon", "bluetooth", "find"]),
    ("Apps and scripts", &["apps", "kit", "modules", "sandbox", "script"]),
    ("How it looks", &["design", "look", "packs", "themes"]),
    ("Computers, phones and agents", &["device", "link", "oxi"]),
    ("Installing and updating", &["update"]),
];
/// For these nothing changes who uses a Flipper.
const FOR_US: [&str; 9] = ["bundle", "budget", "ci", "emulator", "ledger", "oracle", "parity", "scripts", "tools"];

#[derive(Debug, PartialEq, Eq)]
struct Change {
    /// It mends something that was there.
    is_fix: bool,
    /// Empty when it is about everything.
    scope: String,
    says: String,
    number: u32,
}

pub fn write(source: &Source, page: &str) -> Result<String> {
    let before = before(source)?;
    let range = before.as_ref().map_or(source.commit.clone(), |before| format!("{before}..{}", source.commit));
    // `main` has one commit for each pull request, with its title in the text.
    let log = said(Command::new("git").current_dir(&source.repository).args([
        "log",
        "--first-parent",
        "--format=%s%n%b%x00",
        &range,
    ]))?;
    let changes: Vec<_> = log.split('\0').filter_map(change).collect();
    let mut notes = format!("# Oxiflipper {}\n\n", source.version);
    if source.is_trial {
        write!(notes, "This is a trial of commit {}, and no release.\n\n", source.commit)?;
    }
    write!(
        notes,
        "[How to install it, and how to go back]({HOME}/blob/{}/docs/install.md)\n\n{}\n",
        source.commit,
        section(page, WARNING).ok_or("docs/install.md does not say what does not work yet")?
    )?;
    if !changes.is_empty() {
        notes += "\nWhat follows was merged since the last release. What the list above says is also true of it.\n";
    }
    write_changes(&mut notes, &changes);
    if let Some(before) = before {
        write!(notes, "\n[Everything since {before}]({HOME}/compare/{before}...{})\n", source.commit)?;
    }
    Ok(notes)
}

/// The release before this one. The first has none.
fn before(source: &Source) -> Result<Option<String>> {
    let git = |arguments: &[&str]| said(Command::new("git").current_dir(&source.repository).args(arguments));
    let tags = git(&["tag", "--merged", &source.commit, "--list", "v*", "--sort=-version:refname"])?;
    let own = format!("v{}", source.version);
    Ok(tags.lines().find(|tag| source.is_trial || **tag != own).map(str::to_owned))
}

/// Nothing when it is no pull request, or one that only we notice.
fn change(commit: &str) -> Option<Change> {
    let mut lines = commit.trim_start().lines();
    let first = lines.next()?;
    let (number, title) = match first.strip_prefix("Merge pull request #") {
        Some(rest) => (rest.split(' ').next()?, lines.find(|line| !line.is_empty())?),
        // When all of it became one commit.
        None => first.strip_suffix(')')?.rsplit_once(" (#").map(|(title, number)| (number, title))?,
    };
    let (prefix, says) = title.split_once(": ")?;
    let (kind, scope) = prefix.trim_end_matches('!').split_once('(').unwrap_or((prefix.trim_end_matches('!'), ""));
    let scope = scope.trim_end_matches(')');
    if !["feat", "fix", "perf"].contains(&kind) || FOR_US.contains(&scope) {
        return None;
    }
    let mut letters = says.chars();
    let says = letters.next()?.to_uppercase().chain(letters).collect();
    Some(Change { is_fix: kind == "fix", scope: scope.to_owned(), says, number: number.parse().ok()? })
}

fn write_changes(notes: &mut String, changes: &[Change]) {
    let mut groups: BTreeMap<(bool, usize), Vec<&Change>> = BTreeMap::new();
    for change in changes {
        // What no heading knows is about the whole of it, as is the first one.
        let heading = HEADINGS.iter().position(|(_, scopes)| scopes.contains(&&*change.scope)).unwrap_or(0);
        groups.entry((change.is_fix, heading)).or_default().push(change);
    }
    let mut last = None;
    for ((is_fix, heading), changes) in groups {
        if last != Some(is_fix) {
            *notes += if is_fix { "\n## What works now and did not\n" } else { "\n## What is new\n" };
            last = Some(is_fix);
        }
        *notes += &format!("\n### {}\n\n", HEADINGS[heading].0);
        for Change { says, number, .. } in changes {
            *notes += &format!("- {says}. ([#{number}]({HOME}/pull/{number}))\n");
        }
    }
}

/// With its heading, up to the next one.
fn section<'a>(page: &'a str, heading: &str) -> Option<&'a str> {
    let start = page.find(heading)?;
    let rest = &page[start + heading.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    Some(page[start..start + heading.len() + end].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_loses_its_prefix_and_keeps_its_words() {
        let merge =
            "Merge pull request #41 from somebody/feat/panel\n\nfeat(infrared): a remote learns a panel: all of it\n";
        let expected = Change {
            is_fix: false,
            scope: "infrared".into(),
            says: "A remote learns a panel: all of it".into(),
            number: 41,
        };
        assert_eq!(change(merge), Some(expected));
        let squashed = change("\nfix!: the clock keeps the time (#7)\n\n* one\n* two").expect("a change");
        assert_eq!((squashed.is_fix, &*squashed.scope, squashed.number), (true, "", 7));
        assert_eq!(squashed.says, "The clock keeps the time");
        for not_for_a_person in [
            "Merge pull request #3 from somebody/docs\n\ndocs: say what parity means",
            "Merge pull request #5 from somebody/emulator\n\nfeat(emulator): the whole firmware starts",
            "Merge main into the areas",
            "feat(nfc): one commit of a branch",
        ] {
            assert_eq!(change(not_for_a_person), None);
        }
    }
}
