// SPDX-License-Identifier: GPL-3.0-only

//! What goes to the trash comes back as it was, whatever happens to the card in between.

use std::cell::{Cell, RefCell};

use oxiflipper_archive::WINDOW;
use oxiflipper_design::Text;
use oxiflipper_ports::{Desk, Files, Missed, Path, PlainFiles, Slot, Stand, Stop, serve};
use oxiflipper_pretend::{Device, Tasks, standing};
use oxiflipper_storage::{Error, Fault, Stamp, Storage};
use oxiflipper_trash::plain::{self, Gone};
use oxiflipper_trash::{
    Back, Between, End, MOST, Measured, Over, Put, Watch, Who, clear, copy, empty, measure, merge, pack, page, put,
    read, restore, totals, unpack, unpacked_size,
};

const NOW: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 30, second: 0 };
const ROOM: u64 = 1 << 20;

struct Room {
    device: Device,
    desk: Desk,
}

impl Room {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let device = Device::new();
        files.iter().for_each(|(path, bytes)| device.card.put(path, bytes));
        Self { device, desk: Desk::new() }
    }

    /// Mounts the card and does something with it, to its end.
    fn run<T>(&self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.device.card.clone()));
                serve(async || storage.borrow_mut(), &[&self.desk], Box::leak(Box::default()), &self.device.clock).await
            });
            tasks.add(async {
                Slot::new(&self.desk).mount().await.expect("a card");
                done.set(Some(work(&mut Files::new(&self.desk)).await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names = self.device.card.names(folder);
        names.sort();
        names
    }
}

fn thing<'a>(path: &'a str, parts: &'a [&'a str], bytes: u64) -> Put<'a> {
    Put { path, parts, with: None, who: &Who::Person, when: NOW, bytes, favorite: Some(3) }
}

fn path_of(path: &str) -> Path<'_> {
    Path::named(path).expect("a path")
}

fn ids(room: &Room) -> Vec<u32> {
    room.run(async |files| {
        let mut ids = [0; 5];
        let count = page(files, u32::MAX, &mut ids).await.expect("a trash");
        ids[..count].to_vec()
    })
}

#[test]
fn a_thing_with_two_files_comes_back_whole_beside_the_one_that_took_its_name() {
    let room = Room::new(&[("nfc/home/Casa.nfc", b"card"), ("nfc/home/Casa.shd", b"shadow")]);
    let parts = [".nfc", ".shd"];
    let id = room.run(async |files| put(files, thing("/ext/nfc/home/Casa.nfc", &parts, 10), ROOM).await);
    let id = id.expect("room");
    assert_eq!(room.names("nfc/home"), [""; 0]);
    let kept = room.run(async |files| read(files, id).await).expect("it is there");
    assert_eq!((kept.name.as_str(), kept.when, kept.who), ("Casa.nfc", Some(NOW), Who::Person));
    assert_eq!(kept.was_in.as_ref().map(|folder| folder.as_str()), Some("/ext/nfc/home"));

    // Another one has the name of the second file by now.
    room.device.card.put("nfc/home/casa.shd", b"other");
    let Back { path, favorite, .. } = room.run(async |files| restore(files, id).await).expect("it is there");
    assert_eq!((path.as_str(), favorite), ("/ext/nfc/home/Casa 2.nfc", Some(3)));
    assert_eq!(room.names("nfc/home"), ["Casa 2.nfc", "Casa 2.shd", "casa.shd"]);
    assert_eq!(room.device.card.file("nfc/home/Casa 2.shd").as_deref(), Some(&b"shadow"[..]));
    assert_eq!(room.names(".trash"), [""; 0]);
}

/// A program puts things there with code of its own, and the person takes them back with the other.
#[test]
fn what_a_program_deletes_is_there_as_any_other_thing() {
    let files: &[(&str, &[u8])] = &[
        ("nfc/old.nfc", b"old"),
        ("nfc/home/a.nfc", b"card"),
        ("nfc/home/in/b.nfc", b"other"),
        ("apps_data/home/it.txt", b"its"),
    ];
    let room: &'static Room = Box::leak(Box::new(Room::new(files)));
    let delete = |path: &'static str, with: Option<&'static str>, most| {
        room.run(async |_| {
            let work = move |here: &dyn oxiflipper_ports::Here| {
                let stop = Stop::new();
                let files = PlainFiles::new(&room.desk, Stand::new(here, &stop));
                let bytes = plain::weigh(files, path).or_else(|_| files.stat(path_of(path)).map(|info| info.size))?;
                let bytes = bytes + with.map_or(Ok(0), |with| plain::weigh(files, with))?;
                let who = Who::Program(Text::of("x.js"));
                plain::put(files, Gone { path, with, who: &who, when: NOW, bytes }, most)
            };
            standing(work).await
        })
    };
    assert_eq!(delete("/ext/nfc/old.nfc", None, ROOM), Ok(1));
    assert_eq!(delete("/ext/nfc/home", None, 8), Err(Missed::Card(Error::TooLarge)));
    // Two things with one name cannot both be in the place of one, so neither goes.
    assert_eq!(delete("/ext/nfc/home", Some("/ext/apps_data/home"), ROOM), Err(Missed::Card(Error::Exists)));
    assert_eq!((ids(room), room.names("nfc/home").len()), (vec![1], 2));
    // The oldest thing goes, because there is no room for both.
    assert_eq!(delete("/ext/nfc/home", Some("/ext/apps_data"), 12), Ok(2));
    assert_eq!((ids(room), room.names(".trash")), (vec![2], vec!["2".into(), "2-12.txt".into()]));
    let kept = room.run(async |files| read(files, 2).await).expect("it is there");
    assert_eq!((kept.who, kept.when, kept.bytes), (Who::Program(Text::of("x.js")), Some(NOW), Some(12)));
    let back = room.run(async |files| restore(files, 2).await).expect("it is there");
    assert_eq!((back.path.as_str(), back.is_folder), ("/ext/nfc/home", true));
    assert_eq!(room.device.card.file("nfc/home/in/b.nfc").as_deref(), Some(&b"other"[..]));
    assert_eq!(room.device.card.file("apps_data/home/it.txt").as_deref(), Some(&b"its"[..]));
}

/// The card goes out after each block that is written, one after the other, and the person asks for the thing again.
#[test]
fn a_thing_that_comes_back_in_two_goes_keeps_its_files_together() {
    for writes in 0.. {
        let room = Room::new(&[("nfc/a.nfc", b"card"), ("nfc/a.shd", b"shadow")]);
        let id = room.run(async |files| put(files, thing("/ext/nfc/a.nfc", &[".nfc", ".shd"], 10), ROOM).await);
        let id = id.expect("room");
        // The first name is not free.
        room.device.card.put("nfc/a.nfc", b"other");
        let first = room.run(async |files| {
            room.device.card.fail_after(writes, Fault::Gone);
            restore(files, id).await
        });
        room.device.card.heal();
        let is_back = room.device.card.file("nfc/a 2.nfc").is_some();
        if !is_back {
            let back = room.run(async |files| restore(files, id).await).expect("it is still there");
            assert_eq!(back.path.as_str(), "/ext/nfc/a 2.nfc", "after {writes} blocks");
        }
        assert_eq!(room.names("nfc"), ["a 2.nfc", "a 2.shd", "a.nfc"], "after {writes} blocks");
        if first.is_ok() {
            return;
        }
    }
}

#[test]
fn what_goes_with_a_thing_comes_back_to_its_own_place() {
    let room = Room::new(&[("apps/Games/snake.oxa", b"mod"), ("apps_data/snake/best.txt", b"40")]);
    room.run(async |files| {
        let whole = Put { with: Some("/ext/apps_data/snake"), ..thing("/ext/apps/Games/snake.oxa", &[], 5) };
        // Nothing goes when a part of it cannot.
        assert_eq!(put(files, Put { with: Some("/ext/.trash"), ..whole }, ROOM).await, Err(Error::Protected));
        let id = put(files, whole, ROOM).await.expect("room");
        assert_eq!(totals(files).await.expect("a trash").things, 1);
        assert_eq!(restore(files, id).await.expect("it is there").path.as_str(), "/ext/apps/Games/snake.oxa");
    });
    assert_eq!(room.names("apps/Games"), ["snake.oxa"]);
    assert_eq!(room.device.card.file("apps_data/snake/best.txt").as_deref(), Some(&b"40"[..]));
    assert_eq!(room.names(".trash"), [""; 0]);
}

#[test]
fn a_folder_that_is_gone_is_made_again_and_nothing_is_said_of_an_unknown_one() {
    let room = Room::new(&[("infrared/old/TV.ir", b"tv"), (".trash/7/by hand.txt", b"?"), (".trash/notes.txt", b"!")]);
    let back = room.run(async |files| {
        let id = put(files, thing("/ext/infrared/old/TV.ir", &[], 2), ROOM).await.expect("room");
        clear(files, "/ext/infrared", &mut |_| {}).await.expect("a folder");
        assert_eq!(id, 8);
        let back = restore(files, id).await.expect("it is there");
        let unknown = restore(files, 7).await.expect("a thing without a record");
        assert_eq!(unknown.path.as_str(), "/ext/by hand.txt");
        back
    });
    assert_eq!(back.path.as_str(), "/ext/infrared/old/TV.ir");
    assert_eq!(room.names(".trash"), ["notes.txt"]);
}

#[test]
fn the_oldest_go_for_a_new_one_and_only_then() {
    let names: Vec<String> = (0..6).map(|at| format!("{at}.txt")).collect();
    let room = Room::new(&names.iter().map(|name| (name.as_str(), &b"1234567890"[..])).collect::<Vec<_>>());
    room.run(async |files| {
        for name in &names[..5] {
            put(files, thing(&format!("/ext/{name}"), &[], 10), 45).await.expect("room");
        }
        assert_eq!(put(files, thing("/ext/5.txt", &[], 46), 45).await, Err(Error::TooLarge));
        assert_eq!(put(files, thing("/ext/.trash/5", &[], 1), 45).await, Err(Error::Protected));
    });
    assert_eq!(ids(&room), [5, 4, 3, 2]);
    assert!(room.names("").contains(&"5.txt".to_owned()));
    let mut told = Vec::new();
    let left = room.run(async |files| empty(files, &mut |done, all| told.push((done, all))).await);
    assert_eq!((left, told.last()), (Ok(0), Some(&(4, 4))));
    const { assert!(MOST == 200) };
}

/// The card goes out after each block that is written, one after the other.
#[test]
fn a_thing_is_in_its_place_or_in_the_trash_wherever_the_card_goes_out() {
    for writes in 0.. {
        let room = Room::new(&[("nfc/a.nfc", b"card")]);
        let done = room.run(async |files| {
            room.device.card.fail_after(writes, Fault::Gone);
            put(files, thing("/ext/nfc/a.nfc", &[], 4), ROOM).await
        });
        room.device.card.heal();
        room.run(async |files| totals(files).await).expect("a card that is whole");
        let is_there = room.device.card.file("nfc/a.nfc").is_some();
        let trashed = ids(&room);
        let is_in_trash = trashed.first().is_some_and(|id| {
            room.run(async |files| read(files, *id).await).is_ok_and(|kept| kept.name.as_str() == "a.nfc")
        });
        assert!(is_there != is_in_trash, "after {writes} blocks");
        if done.is_ok() {
            assert!(is_in_trash && writes > 0);
            return;
        }
    }
}

#[test]
fn a_deep_folder_is_measured_and_goes_whole_also_where_its_paths_became_too_long() {
    let name = "a folder with a long name, and thirty-two";
    let deep = [name; 5].join("/");
    let room =
        Room::new(&[(&format!("{deep}/end of it with some more letters.txt"), b"end"), (&format!("{name}/b"), b"")]);
    room.run(async |files| {
        let all = measure(files, &format!("/ext/{name}"), &mut |_| {}).await;
        assert_eq!(all, Ok(Measured { bytes: 3, files: 2, folders: 4 }));
        let id = put(files, thing(&format!("/ext/{name}"), &[], 3), ROOM).await.expect("room");
        assert_eq!(id, 1);
        assert_eq!(empty(files, &mut |_, _| {}).await, Ok(0));
    });
    assert_eq!(room.names(".trash"), [""; 0]);
}

/// A header of tar as `tar --format=ustar` writes it, and the bytes after it.
fn member(name: &str, kind: u8, bytes: &[u8]) -> Vec<u8> {
    let mut block = vec![0; 512];
    let mut put = |at: usize, text: &str| block[at..at + text.len()].copy_from_slice(text.as_bytes());
    put(0, name);
    put(100, "0000644");
    put(124, &format!("{:011o}", bytes.len()));
    put(148, "        ");
    put(257, "ustar");
    put(263, "00");
    block[156] = kind;
    let sum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    block.extend_from_slice(bytes);
    block.resize(block.len().next_multiple_of(512), 0);
    block
}

#[test]
fn an_archive_is_there_whole_or_not_at_all() {
    let long = format!("a/{}.txt", "n".repeat(120));
    // All 100 bytes of the field, as GNU tar and Python write it, with no zero at the end.
    let full = format!("a/{}.sub", "f".repeat(94));
    let mut tar = member("./a/", b'5', b"");
    tar.extend(member("a/one.txt", b'0', &[7; 600]));
    tar.extend(member("././@LongLink", b'L', long.as_bytes()));
    tar.extend(member("a/nnn", b'0', b"two"));
    tar.extend(member(&full, b'0', b"three"));
    let half = tar[..tar.len() - 512].to_vec();
    let between = tar.clone();
    let in_the_zeros = tar[..tar.len() - 100].to_vec();
    tar.extend([0; 1024]);
    let out = [member("../out.txt", b'0', b"x"), vec![0; 1024]].concat();
    let room = Room::new(&[
        ("a.tar", &tar),
        ("between.tar", &between),
        ("half.tar", &half),
        ("no.tar", b"nothing"),
        ("out.tar", &out),
        ("zeros.tar", &in_the_zeros),
    ]);
    let unpack = |archive: &str, to: &str| {
        let (stop, mut space) = (Stop::new(), Box::new([0; WINDOW]));
        room.run(async |files| {
            unpack(
                Between::One(files),
                archive,
                to,
                &mut space,
                Watch { stop: &stop, each: &mut |_| {}, has_begun: &Cell::new(false) },
            )
            .await
        })
    };
    assert_eq!(unpack("/ext/a.tar", "/ext/new"), Ok((End::Whole, 3)));
    assert_eq!(room.device.card.file(&format!("new/{full}")).as_deref(), Some(&b"three"[..]));
    assert_eq!(room.device.card.file("new/a/one.txt").as_deref(), Some(&[7; 600][..]));
    assert_eq!(room.device.card.file(&format!("new/{long}")).as_deref(), Some(&b"two"[..]));
    assert_eq!(unpack("/ext/out.tar", "/ext/out"), Err(Error::BadName));
    assert_eq!(unpack("/ext/no.tar", "/ext/no"), Err(Error::Corrupt));
    for cut in ["half", "between", "zeros"] {
        assert_eq!(unpack(&format!("/ext/{cut}.tar"), "/ext/cut"), Err(Error::Corrupt), "{cut}");
    }
    assert_eq!(room.names(""), ["a.tar", "between.tar", "half.tar", "new", "no.tar", "out.tar", "zeros.tar"]);
}

/// They were made with the scripts of Momentum: see `make.py` beside them.
#[test]
fn the_packed_archives_of_momentum_open_and_damaged_ones_leave_nothing() {
    const GZIP: &[u8] = include_bytes!("../../update/tests/momentum/package/resources.tar.gz");
    const HEATSHRINK: &[u8] = include_bytes!("../../update/tests/momentum/resources.ths");
    let mut wrong = GZIP.to_vec();
    // Only the sum at the end tells.
    wrong[GZIP.len() - 8] ^= 1;
    let files = [("a.TAR.GZ", GZIP), ("a.tgz", GZIP), ("a.ths", HEATSHRINK), ("wrong.tgz", &wrong)];
    let room = Room::new(&[&files[..], &[("cut.ths", &HEATSHRINK[..5000])]].concat());
    let mut space = Box::new([0; WINDOW]);
    let mut unpack = |archive: &str, to: &str| {
        let stop = Stop::new();
        room.run(async |files| {
            unpack(
                Between::One(files),
                archive,
                to,
                &mut space,
                Watch { stop: &stop, each: &mut |_| {}, has_begun: &Cell::new(false) },
            )
            .await
        })
    };
    for (at, name) in ["a.TAR.GZ", "a.tgz", "a.ths"].into_iter().enumerate() {
        assert_eq!(unpack(&format!("/ext/{name}"), &format!("/ext/{at}")), Ok((End::Whole, 5)), "{name}");
        let file = |path: &str| room.device.card.file(&format!("{at}/{path}")).expect("a file");
        assert_eq!(file("infrared/assets/tv.ir"), b"Filetype: IR library file\nVersion: 1\n# Model\n".repeat(40));
        assert_eq!(file("apps/Games/snake.fap"), room.device.card.file("0/apps/Games/snake.fap").expect("a file"));
    }
    assert_eq!(unpack("/ext/wrong.tgz", "/ext/new"), Err(Error::Corrupt));
    assert_eq!(unpack("/ext/cut.ths", "/ext/new"), Err(Error::Corrupt));
    assert!(!room.names("").contains(&"new".to_owned()));
    let size = room.run(async |files| unpacked_size(files, "/ext/a.tgz").await).expect("a file");
    assert!(size > 10_000 && size.is_multiple_of(512));
}

#[test]
fn what_was_packed_comes_out_as_it_was() {
    let long = format!("notes/{}/{}.txt", "folder é".repeat(8), "n".repeat(60));
    let files = [("notes/one.txt", &[7; 600][..]), ("notes/none.txt", b""), (&*long, b"deep"), (".trash/1/x", b"-")];
    let room = Room::new(&files);
    let (stop, mut space) = (Stop::new(), Box::new([0; WINDOW]));
    let pack = |from: &str, to: &str| {
        room.run(async |files| {
            pack(Between::One(files), from, to, Watch { stop: &stop, each: &mut |_| {}, has_begun: &Cell::new(false) })
                .await
        })
    };
    assert_eq!(pack("/ext", "/ext/all.tar"), Ok(End::Whole));
    assert_eq!(pack("/ext/notes/one.txt", "/ext/one.tar"), Ok(End::Whole));
    let mut unpack = |archive: &str, to: &str| {
        room.run(async |files| {
            unpack(
                Between::One(files),
                archive,
                to,
                &mut space,
                Watch { stop: &stop, each: &mut |_| {}, has_begun: &Cell::new(false) },
            )
            .await
        })
    };
    assert_eq!(unpack("/ext/all.tar", "/ext/new"), Ok((End::Whole, 3)));
    assert_eq!(unpack("/ext/one.tar", "/ext/one"), Ok((End::Whole, 1)));
    for (path, bytes) in &files[..3] {
        assert_eq!(room.device.card.file(&format!("new/ext/{path}")).as_deref(), Some(*bytes), "{path}");
    }
    assert_eq!(room.names("one"), ["one.txt"]);
}

/// The card goes out after each block that is written, one after the other, and the same one comes back.
#[test]
fn a_copy_goes_on_with_the_card_that_it_began_on_and_with_no_other() {
    for writes in 0.. {
        let room = Room::new(&[("nfc/a.nfc", &[1; 900]), ("nfc/in/b.nfc", b"2")]);
        let stop = Stop::new();
        let has_begun = Cell::new(false);
        let copy = |breaks: bool| {
            let watch = Watch { stop: &stop, each: &mut |_| {}, has_begun: &has_begun };
            room.run(async |files| {
                if breaks {
                    room.device.card.fail_after(writes, Fault::Gone);
                }
                copy(Between::One(files), "/ext/nfc", "/ext/new", &[], None, watch).await
            })
        };
        let first = copy(true);
        room.device.card.heal();
        if first.is_ok() {
            assert!(writes > 0);
            break;
        }
        assert_eq!(first, Err(Error::Gone));
        match copy(false) {
            Ok(End::Whole) => {
                assert_eq!(room.device.card.file("new/a.nfc").as_deref(), Some(&[1; 900][..]));
                assert_eq!(room.device.card.file("new/in/b.nfc").as_deref(), Some(&b"2"[..]));
            }
            // It was over, and the card was out before anybody heard of it.
            end => assert_eq!(end, Err(Error::Exists)),
        }
        assert_eq!(room.names("nfc"), ["a.nfc", "in"]);
    }
    // Nothing on this one says that it began there.
    let other = Room::new(&[("nfc/a.nfc", b"1")]);
    let (stop, has_begun) = (Stop::new(), Cell::new(true));
    let watch = Watch { stop: &stop, each: &mut |_| {}, has_begun: &has_begun };
    let end = other.run(async |files| copy(Between::One(files), "/ext/nfc", "/ext/new", &[], None, watch).await);
    assert_eq!((end, other.names("")), (Err(Error::Changed), vec!["nfc".to_owned()]));
}

#[test]
fn a_copy_that_is_stopped_leaves_nothing() {
    let room = Room::new(&[("nfc/one.nfc", &[1; 40_000]), ("nfc/in/two.nfc", b"2"), ("other/one.nfc", b"3")]);
    let stop = Stop::new();
    let copied = |stop: &Stop, stops_at: u64| {
        let mut each = |done| {
            if done >= stops_at {
                stop.stop();
            }
        };
        room.run(async |files| {
            copy(
                Between::One(files),
                "/ext/nfc",
                "/ext/new",
                &[],
                None,
                Watch { stop, each: &mut each, has_begun: &Cell::new(false) },
            )
            .await
        })
    };
    assert_eq!(copied(&stop, 20_000), Ok(End::Stopped));
    assert_eq!(room.names(""), ["nfc", "other"]);
    assert_eq!(copied(&Stop::new(), u64::MAX), Ok(End::Whole));
    assert_eq!(room.names(""), ["new", "nfc", "other"]);
    assert_eq!(room.device.card.file("new/in/two.nfc").as_deref(), Some(&b"2"[..]));

    // Two folders that become one keep both files of the same name.
    assert_eq!(room.run(async |files| merge(files, "/ext/new", "/ext/other").await), Ok(1));
    assert_eq!(room.names("other"), ["in", "one 2.nfc", "one.nfc"]);
    assert_eq!(room.names(""), ["nfc", "other"]);
}

#[test]
fn a_folder_that_is_merged_with_itself_or_with_the_one_around_it_keeps_every_name() {
    let room = Room::new(&[("Infrared/TV.ir", b"tv"), ("a/b/b/x", b"x"), ("a/b/b 2/y", b"y"), ("a/b/c/b", b"c")]);
    let merge = |from: &str, to: &str| room.run(async |files| merge(files, from, to).await);
    assert_eq!(merge("/ext/Infrared", "/ext/INFRARED"), Ok(0));
    assert_eq!((room.names(""), room.names("infrared")), (vec!["INFRARED".into(), "a".into()], vec!["TV.ir".into()]));
    assert_eq!(merge("/ext/a", "/ext/A/b"), Err(Error::Inside));
    assert_eq!(merge("/ext/a/b", "/ext/A"), Ok(0));
    assert_eq!((room.names("a"), room.names("a/b")), (["b", "b 2", "c"].map(String::from).into(), vec!["x".into()]));
    assert_eq!((room.names("a/b 2"), room.names("a/c")), (vec!["y".to_owned()], vec!["b".to_owned()]));
}

/// The new one is copied over the old one, and the card goes out after each block that is written.
#[test]
fn what_is_replaced_is_in_its_place_until_the_copy_is_whole() {
    let mut outs = 0;
    for writes in 0.. {
        let room = Room::new(&[("new.nfc", &[1; 900]), ("nfc/a.nfc", b"old"), ("nfc/a.shd", b"its shadow")]);
        let stop = Stop::new();
        let done = room.run(async |files| {
            room.device.card.fail_after(writes, Fault::Damaged);
            let parts = [".nfc", ".shd"];
            let over = Over { old: thing("/ext/nfc/a.nfc", &parts, 13), room: ROOM };
            let watch = Watch { stop: &stop, each: &mut |_| {}, has_begun: &Cell::new(false) };
            copy(Between::One(files), "/ext/new.nfc", "/ext/nfc/a.nfc", &parts, Some(over), watch).await
        });
        room.device.card.heal();
        if done.is_ok() {
            assert_eq!(room.device.card.file("nfc/a.nfc").as_deref(), Some(&[1; 900][..]));
            assert_eq!((room.names("nfc"), ids(&room)), (vec!["a.nfc".to_owned()], vec![1]));
            assert!(outs > 0);
            break;
        }
        let is_there = room.device.card.file("nfc/a.nfc").as_deref() == Some(&b"old"[..]);
        let kept = room.run(async |files| read(files, 1).await);
        assert!(is_there || kept.is_ok_and(|kept| kept.name.as_str() == "a.nfc"), "after {writes} blocks");
        outs += u32::from(is_there);
    }

    let room = Room::new(&[("one/a", &[1; 40_000]), ("two", b"old"), (".trash/1/x", b"-"), (".trash/1-1.txt", b"")]);
    let stop = Stop::new();
    let copied = |from: &str, to: &str, over: Option<Over<'_>>| {
        let mut each = |done| {
            if done == 40_000 && to == "/ext/two" {
                stop.stop()
            }
        };
        room.run(async |files| {
            let watch = Watch { stop: &stop, each: &mut each, has_begun: &Cell::new(false) };
            copy(Between::One(files), from, to, &[], over, watch).await
        })
    };
    // The whole card goes into a folder of its own, without what was deleted and without the copy itself.
    assert_eq!(copied("/ext", "/ext/all", None), Ok(End::Whole));
    assert_eq!(room.names("all"), ["one", "two"]);
    let over = Over { old: thing("/ext/two", &[], 3), room: ROOM };
    assert_eq!(copied("/ext", "/ext/two", Some(over)), Ok(End::Stopped));
    assert_eq!(room.device.card.file("two").as_deref(), Some(&b"old"[..]));
}
