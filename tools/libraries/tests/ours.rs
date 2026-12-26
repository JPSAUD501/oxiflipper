// SPDX-License-Identifier: GPL-3.0-only

//! The index of each library that comes with the firmware, against what is in the library.

use std::{collections::BTreeMap, fs, path::Path};

use oxiflipper_files::{Reader, parts};
use oxiflipper_infrared::{Code, Group, Index, Raw, Signal, SignalReader, Spot, name};
use oxiflipper_libraries::Repeat;

fn record<const SIZE: usize>(index: &[u8], at: u64) -> &[u8; SIZE] {
    index[at as usize..].first_chunk().expect("it is there")
}

/// The name of each library and what is in it.
fn libraries() -> Vec<(String, Vec<u8>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocols/infrared/libraries");
    let files = fs::read_dir(folder).expect("it is there").map(|file| file.expect("it is there").path());
    files
        .filter(|path| path.extension().is_some_and(|kind| kind == "ir"))
        .map(|path| {
            let name = path.file_name().and_then(|name| name.to_str()).expect("it is a text");
            (name.to_owned(), fs::read(&path).expect("it is there"))
        })
        .collect()
}

/// `cargo libraries tidy` takes them out.
#[test]
fn no_library_has_a_signal_twice() {
    for (file, library) in libraries() {
        let (_, repeats) = oxiflipper_libraries::tidy(&file, &library).expect("it is a library");
        assert_eq!(repeats, [], "{file}");
    }
}

#[test]
fn what_a_library_has_twice_goes_and_the_rest_stays_as_it_was() {
    let signal = |name: &str, command: &str| {
        format!("name: {name}\ntype: parsed\nprotocol: NEC\naddress: 04 00 00 00\ncommand: {command} 00 00 00\n")
    };
    let (power, mute, vol_up) = (signal("Power", "01"), signal("Mute", "02"), signal("Vol_up", "03"));
    // Another button is no repeat, whatever its code is.
    let play = signal("Play", "02");
    let start = "Filetype: IR library file\nVersion: 1\n# Checked in May\n# Model: One\n";
    let library = format!(
        "{start}{power}#\n{power}#\n{mute}# Model: Two\n#\n{mute}#\n{vol_up}#\n{play}# Model: Three\n#\n{power}# The end\n"
    );
    let repeat =
        |line, name: &str, model: &str, first| Repeat { line, name: name.into(), model: Some(model.into()), first };
    let (one, two, three) =
        (repeat(11, "Power", "One", 5), repeat(24, "Mute", "Two", 17), repeat(43, "Power", "Three", 5));
    let tidy = |file| {
        let (tidied, repeats) = oxiflipper_libraries::tidy(file, library.as_bytes()).expect("it is a library");
        (String::from_utf8(tidied).expect("it is a text"), repeats)
    };

    let after = format!("{mute}# Model: Two\n#\n#\n{vol_up}#\n{play}# The end\n");
    let of_projectors = format!("{start}{power}#\n{power}#\n{after}");
    assert_eq!(tidy("projectors.ir"), (of_projectors, vec![two.clone(), three.clone()]));
    assert_eq!(tidy("tv.ir"), (format!("{start}{power}#\n{after}"), vec![one, two, three]));
}

#[test]
fn every_signal_is_where_the_index_says() {
    let libraries = libraries();
    assert_eq!(libraries.len(), 9);
    for (path, library) in libraries {
        let bytes = oxiflipper_libraries::index(&library).unwrap_or_else(|flaw| panic!("{path:?}, {flaw}"));
        let index = Index::of(record(&bytes, 0)).expect("it is an index");
        assert_eq!((index.end(), index.library as usize), (bytes.len() as u64, library.len()));

        let mut names = BTreeMap::<String, u32>::new();
        parts::<()>(&library, |part| {
            *names.entry(name(&part).unwrap_or_default().to_ascii_lowercase()).or_default() += 1;
            Ok(())
        })
        .expect("nothing stops it");
        names.remove("");
        for at in 0..index.names.into() {
            let group = Group::of(record(&bytes, index.name_at(at)));
            let mut all = 0;
            for at in group.first..group.first + group.count {
                let spot = Spot::of(record(&bytes, index.spot_at(at)));
                all += u32::from(spot.times);
                let (found, signal) = read(&library, spot);
                assert_eq!(found, group.name(), "{path:?} {spot:?}");
                let Some(message) = signal else { continue };
                // A code has a name, which most of those that say it have too.
                let codes = (0..index.codes).filter_map(|at| Code::of(record(&bytes, index.code_at(at))));
                assert_eq!(codes.filter(|code| code.message == message).count(), 1);
            }
            assert_eq!(names.remove(&group.name().to_ascii_lowercase()), Some(all), "{path:?} {}", group.name());
        }
        assert!(names.is_empty(), "{names:?}");
        let codes: Vec<_> = (0..index.codes).filter_map(|at| Code::of(record(&bytes, index.code_at(at)))).collect();
        assert!(codes.len() == index.codes as usize && codes.is_sorted_by_key(|code| Code::order(&code.message)));
    }
}

/// The name of the signal at this place, and what it says when a protocol knows it.
fn read(library: &[u8], spot: Spot) -> (String, Option<oxiflipper_infrared::Message>) {
    let mut text = &library[spot.place.offset as usize..];
    let mut lines = Reader::<256>::at(spot.place);
    let mut lengths = [0; Raw::MOST];
    let mut reader = SignalReader::new(&mut lengths);
    let mut own = String::new();
    while let Some(part) = lines.next(&mut text) {
        if own.is_empty() {
            own = name(&part).expect("it starts with a name").to_owned();
        }
        match reader.read(&part).expect("it is not damaged") {
            Some(Signal::Known(message)) => return (own, Some(message)),
            Some(Signal::Raw(raw)) => return (own, raw.message()),
            None => {}
        }
    }
    panic!("{own} has no signal")
}
