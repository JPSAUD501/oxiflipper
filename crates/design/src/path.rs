// SPDX-License-Identifier: GPL-3.0-only

use crate::is_same_name;

/// What a path has behind this folder, which is nothing when it is the folder itself. None is a path to somewhere else,
/// also to a folder whose name only begins like this one. The card takes "A" and "a" for the same.
///
/// So a folder is never copied into itself: `inside(to, from).is_none()`. Both are paths as the card takes them, where
/// no part is `..`.
pub fn inside<'p>(path: &'p str, folder: &str) -> Option<&'p str> {
    let (mut rest, folder) = (path.trim_end_matches('/'), folder.trim_end_matches('/'));
    if folder.is_empty() {
        return Some(rest.trim_start_matches('/'));
    }
    for part in folder.split('/') {
        let (own, after) = rest.split_once('/').unwrap_or((rest, ""));
        if !is_same_name(own, part) {
            return None;
        }
        rest = after;
    }
    Some(rest)
}

/// Whether two paths lead to the same file or folder.
pub fn is_same_path(one: &str, other: &str) -> bool {
    is_same_name(one.trim_end_matches('/'), other.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first three are the examples in upstream's `storage_processing.c`.
    #[test]
    fn only_whole_names_are_inside() {
        assert_eq!(inside("/ext/blah-blah", "/ext/blah"), None);
        assert_eq!(inside("/ext/blah/blah", "/ext/blah"), Some("blah"));
        assert_eq!(inside("/ext/blah", "/ext/blah/blah"), None);
        assert_eq!(inside("/ext/SubGHz/", "/ext/subghz"), Some(""));
        assert_eq!(inside("Portão/a/b.sub", "PORTÃO/"), Some("a/b.sub"));
        assert_eq!([inside("/ext/a", "/"), inside("a/b", ""), inside("a", "/a")], [Some("ext/a"), Some("a/b"), None]);
        assert!(is_same_path("/ext/NFC/", "/ext/nfc") && !is_same_path("/ext/nfc", "/int/nfc"));
    }
}
