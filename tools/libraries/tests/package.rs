// SPDX-License-Identifier: GPL-3.0-only

//! What a person gets on their card, against the code that reads it. Where a file has to be is asked of that code, and
//! never written down here a second time.

use std::cell::RefCell;
use std::path::Path;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner};
use oxiflipper_area_infrared::Work as Remotes;
use oxiflipper_area_rfid as rfid;
use oxiflipper_catalog::{System, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_files::{Error, parts};
use oxiflipper_infrared::Index;
use oxiflipper_libraries::Files;
use oxiflipper_ports::{Desk, Files as OnCard, Slot, serve};
use oxiflipper_pretend::{Device, Heap, Tasks};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_storage::Storage;
use oxiflipper_subghz::{BinRaw, Signal, SubReader};
use oxiflipper_ui::{Language, Settings, Shell};

fn card() -> Files {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    oxiflipper_libraries::card(&root).expect("all of it is there")
}

/// The path of the library that opens when this row of the universal remotes is chosen. The last row looks
/// for a file of the person.
fn library_at(row: usize) -> Option<String> {
    let mut shell = Shell::of_scene(System::<Heap>::default(), Settings::new(Language::English, Turn::Landscape));
    shell.open("infrared.universal", None).expect("it opens");
    for key in std::iter::repeat_n(Key::Down, row).chain([Key::Ok]) {
        shell.press_key(0, key, false).expect("nothing is in the way");
    }
    let ticket = shell.order(|_| Some(1)).expect("it opens something");
    match shell.whole(ticket).expect("its screen is on").work {
        Work::Infrared(Remotes::Library { path }) => Some(path.as_str().to_owned()),
        Work::Files(_) => None,
        _ => panic!("row {row} opens neither"),
    }
}

#[test]
fn every_library_that_the_screen_offers_is_in_the_package() {
    let card = card();
    let offered: Vec<_> = (0..).map_while(library_at).collect();
    assert!(!offered.is_empty());
    for path in offered {
        let path = path.strip_prefix("/ext/").expect("it is on the card");
        assert!(card.contains_key(path), "{path} is not in the package");
        assert!(card.contains_key(&format!("{path}{}", Index::TYPE)), "{path} has no index");
    }
}

/// The job looks for its list itself, on a card that has the package.
#[test]
fn the_country_of_an_animal_has_its_name() {
    let device = Device::new();
    for (path, bytes) in card() {
        device.card.put(&path, &bytes);
    }
    let desks = [Desk::new(), Desk::new()];
    let jobs = Runner::<rfid::Work, rfid::Found, 2>::new();
    let work = rfid::Work::Country { code: 76 };
    jobs.start(Job { number: 1, effect: Effect::Reads, needs: Needs::NOTHING, work }).expect("nothing else runs");
    let mut tasks = Tasks::new();
    tasks.add(async {
        let storage = RefCell::new(Storage::new(device.card.clone()));
        serve(async || storage.borrow_mut(), &[&desks[0], &desks[1]], Box::leak(Box::default()), &device.clock).await
    });
    tasks.add(async {
        Slot::new(&desks[1]).mount().await.expect("the card is in");
        let (running, work) = jobs.next().await;
        let (stop, tell) = (running.stop(), running.tell());
        let ports = rfid::Ports {
            files: OnCard::new(&desks[0]),
            coil: &mut device.coil.clone(),
            clock: &device.clock,
            random: &device.random,
            permit: None,
        };
        running.run(&device.clock, || rfid::keep(&work, ports, stop, &tell)).await
    });
    let mut found = Vec::new();
    loop {
        match jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready((_, News::Fact(fact))) => found.push(fact),
            Poll::Ready((_, News::Ended(_))) => break,
            Poll::Ready(_) => {}
            Poll::Pending => assert!(tasks.step(), "it waits for nothing"),
        }
    }
    let [rfid::Found::Country(name)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(name.as_str(), "Brazil");
}

#[test]
fn every_recording_opens() {
    let card = card();
    let recordings: Vec<_> = card.iter().filter(|(path, _)| path.ends_with(".sub")).collect();
    assert!(!recordings.is_empty());
    for (path, bytes) in recordings {
        let mut bin_raw = BinRaw::EMPTY;
        let mut reader = SubReader::new(Some(&mut bin_raw));
        parts::<Error>(bytes, |part| reader.read(&part).map(drop)).unwrap_or_else(|error| panic!("{path}: {error:?}"));
        let saved = reader.finish().unwrap_or_else(|error| panic!("{path}: {error:?}"));
        assert!(matches!(saved.signal, Signal::Raw(_)), "{path}");
    }
}
