// SPDX-License-Identifier: GPL-3.0-only

//! What nobody packed. None of it makes a file outside of the folder that it is given, or ends the program.

use oxiflipper_archive::{Archive, Damaged, END, Event, Heatshrink, Tar, Tokens, WINDOW, expand, header};
use proptest::prelude::*;

const SUM: std::ops::Range<usize> = 148..156;

/// The start of a file with this name, and with the right sum. It says that it is a file, a folder or something else.
fn head(name: &[u8], prefix: &[u8], kind: u8) -> [u8; 512] {
    let mut head = header("a", Some(0)).expect("the name fits");
    head[..name.len()].copy_from_slice(name);
    head[345..345 + prefix.len()].copy_from_slice(prefix);
    head[156] = kind;
    head[SUM].fill(b' ');
    let sum: u32 = head.iter().map(|byte| u32::from(*byte)).sum();
    head[SUM.start..SUM.end - 2].copy_from_slice(format!("{sum:06o}").as_bytes());
    head[SUM.end - 2] = 0;
    head
}

fn only(head: &[u8; 512]) -> Result<Option<String>, Damaged> {
    let mut tar = Tar::new();
    let event = tar.next(&mut head.as_slice())?;
    Ok(event.map(|event| match event {
        Event::Folder(name) | Event::File(name, _) => name.to_owned(),
        Event::Bytes(_) | Event::End => panic!("a name comes first"),
    }))
}

#[test]
fn a_name_that_leads_out_is_refused() {
    for name in ["../a", "a/../../b", "..", "/a", "a//b", "a/./b", "C:a", "a\\..\\..\\b", "a\nb", "a/.. /b", "a/"] {
        // What ends with a line is a file here.
        let is_fine = name == "a/";
        assert_eq!(only(&head(name.as_bytes(), b"", b'0')).is_ok(), is_fine, "{name}");
    }
    assert_eq!(only(&head(b"b", b"..", b'0')), Err(Damaged));
    assert_eq!(only(&head(b"b", b"a", b'0')), Ok(Some("a/b".to_owned())));
    assert_eq!(only(&head(b"./a/b", b"", b'0')), Ok(Some("a/b".to_owned())));
    // The folder where all of it goes, and a link.
    assert_eq!(only(&head(b"./", b"", b'5')), Ok(Some(String::new())));
    assert_eq!(only(&head(b"a", b"", b'2')), Err(Damaged));
}

#[test]
fn a_copy_from_further_back_than_the_window_is_an_error() {
    // Bit by bit: 1 and the letter, then 0, the 199 and the 1 that ask for two bytes from 200 back.
    let mut file = &[0b1011_0000, 0b1011_0001, 0b1100_0100][..];
    let tokens = Tokens::OF_PICTURES;
    assert_eq!(Heatshrink::new(tokens).next(&mut { file }, &mut [0; 200]), Ok(&b"a\0\0"[..]));
    assert_eq!(Heatshrink::new(tokens).next(&mut file, &mut [0; 199]), Err(Damaged));
}

proptest! {
    #[test]
    fn no_name_leads_out(
        name in prop_oneof!["[a./\\\\ :]{1,99}".prop_map(String::into_bytes), prop::collection::vec(any::<u8>(), 1..100)],
        prefix in "[a./]{0,20}",
        is_folder: bool,
    ) {
        let head = head(&name, prefix.as_bytes(), if is_folder { b'5' } else { b'0' });
        if let Ok(Some(name)) = only(&head) {
            prop_assert!(is_folder && name.is_empty() || name.split('/').all(|part| !matches!(part, "" | "." | "..")));
            prop_assert!(!name.contains(['\\', ':', '\0']));
        }
    }

    #[test]
    fn noise_ends(
        kind in prop::sample::select(vec![
            ("it.tar", &b""[..]),
            ("it.ths", b"HSDS\x01\x08\x04"),
            ("it.ths", b"HSDS\x01\x0f\x0e"),
            ("it.tgz", b"\x1f\x8b\x08\0\0\0\0\0\0\0"),
        ]),
        noise in prop::collection::vec(any::<u8>(), 0..3000),
        piece in 1usize..700,
    ) {
        let (path, start) = kind;
        let file = [start, &noise, &END].concat();
        let (mut archive, mut window) = (Archive::new(), vec![0xAA; WINDOW]);
        archive.begin(path);
        'all: for mut bytes in file.chunks(piece) {
            loop {
                match archive.next(&mut bytes, &mut window) {
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(Damaged) => break 'all,
                }
            }
            prop_assert!(bytes.is_empty(), "it left some without a word");
        }
        let mut room = [0; 1024];
        let count = expand(&mut noise.iter().copied(), &mut room);
        prop_assert!(count.is_none_or(|count| count <= room.len()));
    }
}
