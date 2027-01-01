// SPDX-License-Identifier: GPL-3.0-only

//! The files of the card as a job has them, with other jobs beside it and a card that comes and goes.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::ops::ControlFlow;

use embassy_futures::join::join;
use oxiflipper_files::{Data, Field, Line, Place as TextPlace};
use oxiflipper_ports::{Desk, Files, Folder, Settings, Slot, Stored, Unkept, refuse_late, serve};
use oxiflipper_pretend::{Card, Device, Tasks};
use oxiflipper_storage::{BLOCK, Blank, Error, Place, Stamp, Storage};

const NFC: Folder = Folder::new("nfc");

struct Room {
    device: Device,
    desks: [Desk; 2],
}

impl Room {
    fn new() -> Self {
        Self { device: Device::new(), desks: [Desk::new(), Desk::new()] }
    }

    fn files(&self) -> Files<'_> {
        Files::new(&self.desks[0])
    }

    /// The task that has the card.
    fn tasks(&self) -> Tasks<'_> {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(self.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&self.desks[0], &self.desks[1]],
                Box::leak(Box::default()),
                &self.device.clock,
            )
            .await
        });
        tasks
    }

    /// Mounts the card and does something with it, to its end.
    fn run<T>(&self, work: impl Future<Output = T>) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = self.tasks();
            tasks.add(async {
                Slot::new(&self.desks[1]).mount().await.expect("a card");
                done.set(Some(work.await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    fn card(&self) -> &Card {
        &self.device.card
    }
}

#[test]
fn a_long_folder_is_listed_whole_and_goes_on_from_any_entry() {
    let room = Room::new();
    let long = "a name with accents é ü ç and letters of three bytes 漢字 ".repeat(3);
    let start = |count: usize| long.chars().take(count).collect::<String>();
    let names: Vec<String> = (0..40).map(|at| format!("{at} {}.nfc", start(at * 3))).collect();
    let mut expected = names.clone();
    // As long as a name can be, and so too long for a path of ours.
    let longest = format!("{}.nfc", "漢".repeat(251));
    expected.push(longest.chars().take((255 - 4) / 3).collect());
    room.run(async {
        let mut files = room.files();
        for name in &names {
            files.save(NFC.path(name).expect("a name")).await.expect("room").finish().await.expect("room");
        }
    });
    room.card().put(&format!("nfc/{longest}"), b"");

    let listed: Vec<(String, bool, Place)> = room.run(async {
        let mut files = room.files();
        let mut listed = Vec::new();
        let end = files.list(NFC.itself(), Place::START, |entry| {
            listed.push((entry.name.to_owned(), entry.is_cut, entry.place));
            ControlFlow::Continue(())
        });
        assert_eq!(end.await, Ok(None));
        listed
    });
    let found: Vec<&String> = listed.iter().map(|(name, ..)| name).collect();
    assert_eq!(found, expected.iter().collect::<Vec<_>>());
    assert_eq!(listed.iter().filter(|(_, is_cut, _)| *is_cut).count(), 1);

    room.run(async {
        let mut files = room.files();
        for (at, (_, _, place)) in listed.iter().enumerate() {
            let mut two = Vec::new();
            let next = files.list(NFC.itself(), *place, |entry| {
                if two.len() == 2 {
                    return ControlFlow::Break(());
                }
                two.push(entry.name.to_owned());
                ControlFlow::Continue(())
            });
            assert_eq!(next.await, Ok(listed.get(at + 2).map(|(.., place)| *place)));
            assert!(two.iter().eq(expected[at..].iter().take(2)));
        }
    });
}

#[test]
fn a_file_is_read_and_changed_in_pieces_of_any_size() {
    let room = Room::new();
    let mut expected: Vec<u8> = (0..5000u32).map(|at| (at * 7 % 251) as u8).collect();
    let path = NFC.path("dump.bin").expect("a name");
    room.run(async {
        let mut files = room.files();
        let mut file = files.create(path).await.expect("the folder is made");
        files.write(&mut file, 0, &expected).await.expect("room");
        files.write(&mut file, 700, &[1; 1300]).await.expect("room");
        files.shorten(&mut file, 4000).await.expect("it is longer");
        let mut middle = [0; 1500];
        assert_eq!(files.read(&mut file, 600, &mut middle).await, Ok(1500));
        assert_eq!(middle[..100], expected[600..700]);
        assert_eq!(middle[100..1400], [1; 1300]);
        assert_eq!(files.read(&mut file, 3900, &mut middle).await, Ok(100));
        assert_eq!(files.read(&mut file, 4000, &mut middle).await, Ok(0));
    });
    expected[700..2000].fill(1);
    expected.truncate(4000);
    assert_eq!(room.card().file("nfc/dump.bin"), Some(expected));
}

#[test]
fn a_text_is_read_from_any_line_and_only_as_far_as_somebody_wants() {
    let room = Room::new();
    let lines: Vec<u32> = (0..400).collect();
    let text = lines.iter().map(|line| format!("Line {line}: {}\n", line * line)).collect::<String>();
    // The last one has no end of its own.
    room.card().put("nfc/long.txt", text.trim_end().as_bytes());
    let square = |field: Option<Field<'_>>| field?.value.numbers().one().ok();
    room.run(async {
        let mut files = room.files();
        let mut file = files.open(NFC.path("long.txt").expect("a name")).await.expect("it is there");
        let mut read = Vec::new();
        let mut place = TextPlace::START;
        let flow = files.read_text::<()>(&mut file, TextPlace::START, |part| {
            read.extend(square(part.field));
            if part.place.line == 300 {
                place = part.place;
            }
            ControlFlow::Continue(())
        });
        assert_eq!(flow.await, Ok(ControlFlow::Continue(())));
        assert!(read.iter().copied().eq(lines.iter().map(|line| line * line)));

        let first = files.read_text(&mut file, place, |part| ControlFlow::Break((part.place.line, square(part.field))));
        assert_eq!(first.await, Ok(ControlFlow::Break((300, Some(299 * 299)))));
    });
}

#[test]
fn a_file_that_is_being_saved_goes_first_and_the_others_wait() {
    let room = Room::new();
    let order = RefCell::new(Vec::new());
    let mut tasks = room.tasks();
    tasks.add(async {
        let mut files = room.files();
        Slot::new(&room.desks[0]).mount().await.expect("a card");
        let mut saving = files.save(NFC.path("first").expect("a name")).await.expect("room");
        saving.write(&[1; 3000]).await.expect("room");
        <dyn oxiflipper_ports::Clock>::sleep(&room.device.clock, 100).await;
        saving.finish().await.expect("room");
        order.borrow_mut().push("first");
    });
    tasks.settle();
    tasks.add(async {
        let mut files = Files::new(&room.desks[1]);
        let mut saving = files.save(NFC.path("second").expect("a name")).await.expect("room");
        saving.write(&[2; 3000]).await.expect("room");
        saving.finish().await.expect("room");
        order.borrow_mut().push("second");
    });
    tasks.run_for(&room.device.clock, 200);
    assert_eq!(*order.borrow(), ["first", "second"]);
    assert_eq!(room.card().names("nfc"), ["first", "second"]);
    assert_eq!(room.card().file("nfc/second"), Some(vec![2; 3000]));
}

#[test]
fn others_are_answered_in_the_middle_of_a_question_that_takes_long() {
    const FAR: u64 = 1 << 20;
    let room = Room::new();
    room.card().put("nfc/small", b"mine");
    let [far, small] = ["far", "small"].map(|name| NFC.path(name).expect("a name"));
    let is_over = Cell::new(false);
    let looks = Cell::new(0);
    room.run(join(
        async {
            let mut files = room.files();
            let mut file = files.create(far).await.expect("room");
            files.write(&mut file, FAR, b"end").await.expect("room");
            is_over.set(true);
        },
        async {
            while !is_over.get() {
                Files::new(&room.desks[1]).stat(small).await.expect("it is there");
                looks.set(looks.get() + 1);
            }
        },
    ));
    let mut expected = vec![0; FAR as usize];
    expected.extend(b"end");
    assert!(room.card().file("nfc/far") == Some(expected));
    assert!(looks.get() > 100, "{}", looks.get());
}

/// The card is being prepared, or somebody formats it, and the person goes back.
#[test]
fn what_was_given_up_before_the_card_came_is_not_done() {
    let room = Room::new();
    let [old, new] = ["old", "new"].map(|name| NFC.path(name).expect("a name"));
    room.card().put("nfc/old", b"mine");
    let is_there = Cell::new(true);
    let storage = RefCell::new(Storage::new(room.device.card.clone()));
    let desks = [&room.desks[0], &room.desks[1]];
    let size = Cell::new(None);
    let mut tasks = Tasks::new();
    tasks.add(serve(
        async || {
            while !is_there.get() {
                <dyn oxiflipper_ports::Clock>::sleep(&room.device.clock, 10).await;
            }
            storage.borrow_mut()
        },
        &desks,
        Box::leak(Box::default()),
        &room.device.clock,
    ));
    tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("a card") });
    tasks.settle();

    for step in &[0, 1, 2, 3] {
        is_there.set(false);
        let given_up = tasks.add(async {
            let mut files = room.files();
            match *step {
                0 => files.delete(old).await.expect("it is there"),
                1 => files.rename(old, new).await.expect("it is free"),
                2 => files.replace(old, new).await.expect("it is there"),
                _ => files.save(new).await.expect("room").finish().await.expect("room"),
            }
        });
        tasks.run_for(&room.device.clock, 100);
        tasks.drop(given_up);
        // At the same desk, while the card is still away.
        let asked = tasks.add(async { size.set(Some(room.files().stat(old).await.map(|info| info.size))) });
        tasks.run_for(&room.device.clock, 100);
        is_there.set(true);
        tasks.run_for(&room.device.clock, 100);
        assert!(tasks.is_over(asked) && storage.try_borrow().is_ok(), "{step}");
        assert_eq!((size.take(), room.card().names("nfc")), (Some(Ok(4)), vec!["old".to_owned()]), "{step}");
    }
}

/// The one before stays until the new one is whole, and what a part of that took is free again.
#[test]
fn a_file_whose_saving_is_dropped_anywhere_is_the_old_one_or_the_new() {
    let room = Room::new();
    let path = NFC.path("one").expect("a name");
    let [old, new] = [vec![1; 2000], vec![2; 3000]];
    let mut tasks = room.tasks();
    tasks.finish(Slot::new(&room.desks[1]).mount()).expect("a card");
    let (mut is_over, mut steps) = (false, 0);
    while !is_over {
        steps += 1 + steps / 50;
        for bytes in [&old, &new] {
            let saves = tasks.add(async {
                let mut files = room.files();
                let mut saving = files.save(path).await.expect("room");
                saving.write(bytes).await.expect("room");
                saving.finish().await.expect("room");
            });
            if bytes == &new {
                (0..steps).all(|_| tasks.step());
                is_over = tasks.is_over(saves);
                tasks.drop(saves);
            }
            tasks.settle();
        }
        let found = tasks.finish(async {
            let mut files = Files::new(&room.desks[1]);
            let mut found = vec![0; 4000];
            let mut file = files.open(path).await?;
            let count = files.read(&mut file, 0, &mut found).await?;
            found.truncate(count);
            Ok::<_, Error>(found)
        });
        assert!(found.as_ref() == Ok(&new) || !is_over && found.as_ref() == Ok(&old), "{steps}");
        tasks.settle();
        let size = found.map_or(0, |found| found.len() as u64);
        let other = Room::new();
        other.card().put("nfc/one", &vec![0; size as usize]);
        assert_eq!(room.card().free(), other.card().free(), "{steps}");
    }
    assert!(steps > 40, "{steps}");
}

/// A card can take longer to be prepared than anybody waits for one that is in use, and that is not the same.
#[test]
fn whoever_waits_too_long_is_told_that_the_card_is_in_use_unless_it_is_prepared() {
    let room = Room::new();
    let clock = &room.device.clock;
    let is_preparing = Cell::new(true);
    let storage = RefCell::new(Storage::new(room.device.card.clone()));
    let lend = async || {
        while is_preparing.get() {
            <dyn oxiflipper_ports::Clock>::sleep(clock, 10).await;
        }
        storage.borrow_mut()
    };
    let desks = [&room.desks[0], &room.desks[1]];
    let [slow, quick] = ["slow", "quick"].map(|name| NFC.path(name).expect("a name"));
    let heard = RefCell::new(Vec::new());
    let is_mounted = Cell::new(false);
    let mut tasks = Tasks::new();
    tasks.add(async {
        join(serve(lend, &desks, Box::leak(Box::default()), clock), refuse_late(&desks, clock, &|| is_preparing.get()))
            .await
    });
    tasks.add(async { is_mounted.set(Slot::new(&room.desks[1]).mount().await.is_ok()) });
    tasks.run_for(clock, 10_000);
    assert!(!is_mounted.get());
    is_preparing.set(false);
    tasks.run_for(clock, 100);
    assert!(is_mounted.get());

    tasks.add(async {
        let mut files = room.files();
        let mut saving = files.save(slow).await.expect("room");
        for _ in 0..5 {
            saving.write(&[1; 100]).await.expect("room");
            <dyn oxiflipper_ports::Clock>::sleep(clock, 1000).await;
        }
        saving.finish().await.expect("room");
    });
    tasks.settle();
    tasks.add(async {
        // The second time it is over before anybody lost their patience.
        for _ in 0..2 {
            let saved = match Files::new(&room.desks[1]).save(quick).await {
                Ok(saving) => saving.finish().await,
                Err(error) => Err(error),
            };
            heard.borrow_mut().push((clock.time(), saved));
        }
    });
    tasks.run_for(clock, 20_000);
    assert_eq!(*heard.borrow(), [(13_100, Err(Error::InUse)), (15_100, Ok(()))]);
    assert_eq!(room.card().file("nfc/slow"), Some(vec![1; 500]));
}

#[test]
fn a_file_gets_the_date_of_the_device() {
    let room = Room::new();
    let date = Stamp { year: 2027, month: 3, day: 9, hour: 21, minute: 5, second: 8 };
    room.device.clock.set_date(date);
    let path = NFC.path("card.nfc").expect("a name");
    let info = room.run(async {
        room.files().save(path).await.expect("room").finish().await.expect("room");
        room.files().stat(path).await.expect("it is there")
    });
    assert_eq!((info.modified, info.size, info.is_folder), (date, 0, false));
}

#[test]
fn a_card_that_was_pulled_out_says_so_until_it_is_mounted_again() {
    let room = Room::new();
    let path = NFC.path("card.nfc").expect("a name");
    room.run(async {
        room.card().pull_out();
        assert_eq!(room.files().create(path).await.err(), Some(Error::Gone));
        room.card().put_in();
        assert_eq!(room.files().stat(path).await, Err(Error::Gone));
        Slot::new(&room.desks[1]).mount().await.expect("a card");
        assert_eq!(room.files().stat(path).await, Err(Error::NotFound));
        Slot::new(&room.desks[1]).unmount().await.expect("a card");
        assert_eq!(room.files().stat(path).await, Err(Error::Gone));
    });
}

#[test]
fn the_image_of_a_disk_has_nothing_of_what_was_deleted() {
    let room = Room::new();
    let size = u64::from(Blank::LEAST) * BLOCK as u64;
    let name = |name| NFC.path(name).expect("a name");
    room.run(async {
        let mut files = room.files();
        let mut before = files.save(name("before.bin")).await.expect("room");
        before.write(&vec![0x5a; size as usize]).await.expect("room");
        before.finish().await.expect("room");
        files.delete(name("before.bin")).await.expect("it is there");
        files.create_image(name("disk.img"), size, 7).await.expect("room");
        assert_eq!(files.create_image(name("small.img"), size - 1, 7).await, Err(Error::Unknown));
    });
    let mut expected = vec![0; size as usize];
    for (number, block) in Blank::new(Blank::LEAST, "disk", 7).expect("a size").blocks() {
        expected[number as usize * BLOCK..][..BLOCK].copy_from_slice(&block);
    }
    assert!(room.card().file("nfc/disk.img").expect("it is there") == expected);
    assert_eq!(room.card().names("nfc"), ["disk.img"]);
}

#[test]
fn the_image_of_a_disk_is_called_as_its_file() {
    let room = Room::new();
    let size = u64::from(Blank::LEAST) * BLOCK as u64;
    let names = [("Photos 2026.img", "PHOTOS 2026"), ("férias de verão.img", "FÉRIAS DE V"), ("本.img", "")];
    for (name, label) in names {
        room.run(async {
            room.files().create_image(NFC.path(name).expect("a name"), size, 7).await.expect("room");
        });
        let image = room.card().file(&format!("nfc/{name}")).expect("it is there");
        let blank = Blank::new(Blank::LEAST, label, 7).expect("a label");
        for (number, block) in blank.blocks() {
            assert!(image[number as usize * BLOCK..][..BLOCK] == block, "{name}: {number}");
        }
    }
}

#[test]
fn a_job_cannot_take_the_folder_of_its_area_away() {
    let room = Room::new();
    let elsewhere = Folder::CARD.path("elsewhere").expect("a name");
    room.run(async {
        let mut files = room.files();
        files.make_folder(NFC.path("tags").expect("a name")).await.expect("room");
        assert_eq!(files.delete(NFC.itself()).await, Err(Error::Protected));
        assert_eq!(files.rename(NFC.path("").expect("the folder"), elsewhere).await, Err(Error::Protected));
        files.rename(NFC.path("tags").expect("a name"), elsewhere).await.expect("it is free");
    });
    assert_eq!(room.card().names("nfc"), [""; 0]);
    assert!(room.card().names("").contains(&"elsewhere".to_owned()));
}

#[derive(Debug, PartialEq)]
struct Look {
    brightness: u32,
    is_dark: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { brightness: 60, is_dark: false }
    }
}

impl Stored for Look {
    const NAME: &str = "look";

    fn read(&mut self, Field { key, value }: Field<'_>) {
        match key {
            "brightness" => self.brightness = value.numbers().one().unwrap_or(self.brightness),
            "is_dark" => self.is_dark = value.switches().one().unwrap_or(self.is_dark),
            _ => {}
        }
    }

    fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        [Line::Field("brightness", Data::Number(self.brightness)), Line::Field("is_dark", Data::Switch(self.is_dark))]
            .into_iter()
    }
}

#[test]
fn settings_survive_another_version_and_a_store_that_is_busy() {
    let store = Device::new().store;
    let settings = Settings::new(&store);
    assert_eq!(settings.load::<Look>(), Look::default());
    let look = Look { brightness: 35, is_dark: true };
    settings.keep(&look).expect("room");
    assert_eq!(settings.load::<Look>(), look);

    store.set_busy(true);
    assert_eq!(settings.keep(&Look::default()), Err(Unkept::NotYet));
    assert_eq!(settings.load::<Look>(), look);

    // A field that this version does not have, a value that it does not take, and no end after the last line.
    store.put("look", "Filetype: Oxiflipper settings\nVersion: 9\nfont: large\nbrightness: high\nis_dark: true");
    assert_eq!(settings.load::<Look>(), Look { brightness: 60, is_dark: true });
}
