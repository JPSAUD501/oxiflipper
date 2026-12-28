// SPDX-License-Identifier: GPL-3.0-only

//! The same files as Momentum's packer, byte by byte. The themes are ours, and `tools/oracle/packer.py` had them packed.

mod common;

use std::collections::BTreeMap;

use common::Folder;
use oxiflipper_themes::{Theme, find};

fn files(case: &oxiflipper_golden::Case, key: &str) -> BTreeMap<String, Vec<u8>> {
    let byte = |at: usize, hex: &str| u8::from_str_radix(&hex[at..at + 2], 16).expect("two digits");
    let file = |line: &str| {
        let (path, hex) = line.split_once(' ').unwrap_or((line, ""));
        (path.to_owned(), (0..hex.len()).step_by(2).map(|at| byte(at, hex)).collect())
    };
    case.all(key).map(file).collect()
}

fn packed(theme: &Theme) -> BTreeMap<String, Vec<u8>> {
    let packed = theme.pack().expect("the folder can be read");
    packed.files.into_iter().map(|(path, file)| (path, file.bytes)).collect()
}

#[test]
fn a_theme_is_the_same_files_as_from_momentum() {
    let golden = oxiflipper_golden::open("packs/packer");
    assert!(!golden.cases().is_empty());
    for (at, case) in golden.cases().iter().enumerate() {
        let folder = Folder::new(&format!("packer-{at}"));
        for (key, name) in [("file", "Source"), ("packed", "Packed")] {
            for (path, bytes) in files(case, key) {
                folder.put(&format!("{name}/{path}"), &bytes);
            }
        }
        let expected = files(case, "packed");
        // The second one is packed already, and comes out as it was.
        let themes = find(folder.path()).expect("two themes");
        assert_eq!(themes.iter().map(|theme| theme.name.as_str()).collect::<Vec<_>>(), ["Packed", "Source"]);
        for theme in themes {
            let own = packed(&theme);
            assert!(own.keys().eq(expected.keys()), "{}, {}: {:?}", case.name(), theme.name, own.keys());
            for (path, bytes) in &expected {
                assert!(own.get(path) == Some(bytes), "{}, {}: {path}", case.name(), theme.name);
            }
        }
    }
}
