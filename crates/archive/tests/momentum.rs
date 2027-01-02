// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum packs is read here, and what is made here is what Momentum read.

use oxiflipper_archive::{
    Archive, Damaged, END, Event, Heatshrink, Tokens, Unpacker, WINDOW, expand, filling, header, squeeze,
};
use oxiflipper_golden::{Case, open, unquote};

/// How many bytes come at once.
const PIECES: [usize; 4] = [1, 7, 512, usize::MAX];

type Entries = Vec<(String, Option<Vec<u8>>)>;

fn read(path: &str, file: &[u8], piece: usize, window: &mut [u8]) -> Result<Entries, Damaged> {
    let mut archive = Archive::new();
    archive.begin(path);
    let mut entries = Entries::new();
    for mut bytes in file.chunks(piece.min(file.len())) {
        while let Some(event) = archive.next(&mut bytes, window)? {
            match event {
                Event::Folder(name) => entries.push((name.to_owned(), None)),
                Event::File(name, _) => entries.push((name.to_owned(), Some(Vec::new()))),
                Event::Bytes(bytes) => {
                    entries.last_mut().and_then(|(_, file)| file.as_mut()).expect("a file").extend(bytes)
                }
                Event::End => {}
            }
        }
    }
    archive.finish()?;
    Ok(entries)
}

fn entries(case: &Case) -> Entries {
    let text = |value: &str| String::from_utf8(unquote(value)).expect("a name");
    let mut entries = Entries::new();
    for (key, value) in case.fields() {
        match key {
            "folder" => entries.push((text(value), None)),
            "name" => entries.push((text(value), Some(Vec::new()))),
            "bytes" => entries.last_mut().expect("a name comes before").1 = Some(unquote(value)),
            _ => {}
        }
    }
    entries
}

#[test]
fn an_archive_has_what_momentum_finds_in_it() {
    // The same window every time, because a packed archive starts as if it was empty.
    let mut window = vec![0xAA; WINDOW];
    for case in open("toolbox/archives").cases() {
        for piece in PIECES {
            let read = read(case.get("path"), &case.hex("file"), piece, &mut window);
            let expected = (case.get("whole") == "true").then(|| entries(case)).ok_or(Damaged);
            assert_eq!(read, expected, "{} in pieces of {piece}", case.name());
        }
    }
}

#[test]
fn an_archive_is_made_as_momentum_read_it() {
    let golden = open("toolbox/archives");
    let case = golden.cases().iter().find(|case| case.name() == "made by us").expect("it was recorded");
    let mut file = Vec::new();
    for (name, bytes) in entries(case) {
        let size = bytes.as_ref().map(|bytes| bytes.len() as u64);
        file.extend(header(&name, size).expect("the name fits"));
        file.extend(bytes.iter().flatten());
        file.extend(filling(size.unwrap_or(0)));
    }
    file.extend(END);
    assert!(file == case.hex("file"));
}

#[test]
fn a_stream_unpacks_to_what_momentum_reads() {
    let mut window = vec![0xAA; WINDOW];
    for case in open("toolbox/packed").cases() {
        let file = case.hex("file");
        let packing = case.get("packing");
        for piece in PIECES {
            let mut plain = Vec::<u8>::new();
            if let Some(sizes) = packing.strip_prefix("heatshrink ") {
                let (window, ahead) = sizes.split_once(' ').expect("two sizes");
                let (window, ahead) = (window.parse().expect("a size"), ahead.parse().expect("a size"));
                let mut stream = Heatshrink::new(Tokens::new(window, ahead).expect("Momentum made it"));
                let mut room = vec![0xAA; 1 << window];
                for mut bytes in file.chunks(piece.min(file.len())) {
                    while let new @ [_, ..] = stream.next(&mut bytes, &mut room).expect("it is whole") {
                        plain.extend(new);
                    }
                }
                stream.finish().expect("it is whole");
            } else {
                let mut unpacker = Unpacker::new("it.tgz");
                for mut bytes in file.chunks(piece.min(file.len())) {
                    while let new @ [_, ..] = unpacker.next(&mut bytes, &mut window).expect("it is whole") {
                        plain.extend(new);
                    }
                }
                unpacker.finish().expect("it is whole");
            }
            // All of it, its start after going back there, and the second half after leaving out the first.
            for part in case.all("read") {
                let (end, bytes) = part.split_once(' ').expect("a place and bytes");
                let end: usize = end.parse().expect("a place");
                let hex: String = plain[end - bytes.len() / 2..end].iter().map(|byte| format!("{byte:02X}")).collect();
                assert_eq!(hex, bytes, "{} in pieces of {piece}", case.name());
            }
        }
    }
}

#[test]
fn something_small_is_packed_as_momentum_packs_it() {
    for case in open("toolbox/packed").cases().iter().filter(|case| case.get("packing") == "heatshrink 8 4") {
        let file = case.hex("file");
        let [low, high] = (file.len() as u16).to_le_bytes();
        let file = [&[1, 0, low, high], file.as_slice()].concat();
        let mut plain = vec![0; 2000];
        let count = expand(&mut file.iter().copied(), &mut plain).expect("it has a start");
        assert!(squeeze(&plain[..count]).eq(file), "{}", case.name());
    }
}
